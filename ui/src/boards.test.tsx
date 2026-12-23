import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Ability, BoardRules, CardFilter, CombatRules, GameRules, MatchCardView, MatchView, MatchZoneView, SetupSnapshot, Step } from "./api/types";
import { demoSnapshot } from "./test/demoSnapshot";

const mockApi = vi.hoisted(() => ({ effectLibrary: vi.fn(), listCards: vi.fn(), listSharedAbilities: vi.fn() }));
vi.mock("./api/client", async (orig) => {
  const actual = await orig<typeof import("./api/client")>();
  return { ...actual, api: mockApi };
});

import { BoardFilterFields, MoveStep } from "./effects/board";
import { describeAbility } from "./effects/describe";
import { BoardEditor, boardSummary } from "./setup/BoardEditor";
import { CombatEditor } from "./setup/CombatEditor";
import { BoardCards, SpacePicker, spaceRows, tableZones } from "./table/board";
import { fightBadge, FightButtons, fightDrop, FightPanel } from "./table/fight";

const snap = demoSnapshot();
const lanes: BoardRules = { layout: "lanes", zone: "field", columns: 3, rows: 2, names: ["Left", "", "Right"] };
const withBoard = (board: BoardRules): SetupSnapshot => ({ ...snap, rules: { ...snap.rules, board } });

beforeEach(() => {
  mockApi.effectLibrary.mockResolvedValue([]);
  mockApi.listCards.mockResolvedValue([]);
});

describe("the board editor", () => {
  function Harness({ onValue }: { onValue: (r: GameRules) => void }) {
    const [rules, setRules] = useState(snap.rules);
    return (
      <BoardEditor
        rules={rules}
        snap={snap}
        onChange={(board) => {
          const next = { ...rules, board };
          setRules(next);
          onValue(next);
        }}
      />
    );
  }

  it("sets up lanes and keeps only what is used", async () => {
    const user = userEvent.setup();
    let rules = snap.rules;
    render(<Harness onValue={(r) => (rules = r)} />);
    await user.selectOptions(screen.getByLabelText("Board"), "lanes");
    const zone = snap.rules.zones.find((z) => z.role === "play" && !z.shared)!.id;
    expect(rules.board).toEqual({ layout: "lanes", zone, columns: 3, rows: 1 });
    await user.type(screen.getByLabelText("Name of lane 2"), "Mid");
    expect(rules.board!.names).toEqual(["", "Mid", ""]);
    await user.clear(screen.getByLabelText("Name of lane 2"));
    expect(rules.board).not.toHaveProperty("names");
    await user.click(screen.getByLabelText(snap.cardTypes[0].name));
    expect(rules.board!.cardTypes).toEqual([snap.cardTypes[0].id]);
    expect(boardSummary(rules)).toBe("3 lanes, 1 space each");
    await user.selectOptions(screen.getByLabelText("Board"), "grid");
    expect(rules.board).toEqual({ layout: "grid", zone, columns: 5, rows: 5, placement: { kind: "ownRows", rows: 1 } });
    await user.selectOptions(screen.getByLabelText("Cards can be played to"), "anywhere");
    expect(rules.board).not.toHaveProperty("placement");
    await user.selectOptions(screen.getByLabelText("Board"), "");
    expect(rules.board).toBeUndefined();
  });
});

describe("the combat system's settings", () => {
  it("starts from the game's own numbers and can be turned off again", async () => {
    const user = userEvent.setup();
    let combat: CombatRules | undefined;
    const check = vi.fn();
    function Harness() {
      const [rules, setRules] = useState<GameRules>({ ...snap.rules, stateChecks: [] });
      return (
        <CombatEditor
          rules={rules}
          snap={snap}
          onAddCheck={check}
          onChange={(c) => {
            combat = c;
            setRules({ ...rules, combat: c });
          }}
        />
      );
    }
    render(<Harness />);
    await user.selectOptions(screen.getByLabelText("How cards fight"), "system");
    expect(combat!.system).toMatchObject({ attack: "attack", health: "health", taps: true, fightBack: true });
    expect(combat!.system!.resource).toBeTruthy();
    await user.click(screen.getByLabelText("Attacking taps the card"));
    await user.click(screen.getByLabelText("Only one attack a turn (with any number of cards)"));
    expect(combat!.system).toMatchObject({ taps: false, once: true });
    await user.click(screen.getByLabelText("Only one attack a turn (with any number of cards)"));
    expect(combat!.system).not.toHaveProperty("once");
    await user.click(screen.getByRole("button", { name: /Destroy cards at 0/ }));
    expect(check).toHaveBeenCalledWith("health");
    await user.selectOptions(screen.getByLabelText("How cards fight"), "abilities");
    expect(combat).toBeUndefined();
  });
});

describe("abilities on a board", () => {
  const s = withBoard(lanes);

  it("filters by where a card stands", async () => {
    const user = userEvent.setup();
    let filter: CardFilter = {};
    function Harness() {
      const [f, setF] = useState<CardFilter>({});
      return (
        <BoardFilterFields
          value={f}
          snap={s}
          subjects={[
            { value: "this", label: "This card" },
            { value: "trigger", label: "That card" },
          ]}
          onChange={(p) => {
            filter = { ...f, ...p };
            setF(filter);
          }}
        />
      );
    }
    render(<Harness />);
    await user.selectOptions(screen.getByLabelText("Where on the board"), "within");
    expect(filter.near).toEqual({ how: "within" });
    await user.selectOptions(screen.getByLabelText("Compared with"), "trigger");
    expect(filter.near).toEqual({ how: "within", of: "trigger" });
    await user.selectOptions(screen.getByLabelText("Where on the board"), "opposite");
    await user.selectOptions(screen.getByLabelText("Lane"), "Right");
    expect(filter).toEqual({ near: { how: "opposite", of: "trigger" }, lane: 3 });
    await user.selectOptions(screen.getByLabelText("Where on the board"), "");
    expect(filter.near).toBeUndefined();
  });

  it("is not offered in a game without a board", () => {
    const { container } = render(<BoardFilterFields value={{}} snap={snap} subjects={[{ value: "this", label: "This card" }]} onChange={() => {}} />);
    expect(container).toBeEmptyDOMElement();
  });

  it("edits a move and says it in words", async () => {
    const user = userEvent.setup();
    let step: Step = { do: "moveOnBoard" };
    function Harness() {
      const [v, setV] = useState<Extract<Step, { do: "moveOnBoard" }>>({ do: "moveOnBoard" });
      return (
        <MoveStep
          step={v}
          scope={{ snap: s, cardRefs: [], cards: [] }}
          refs={[
            { value: "this", label: "This card" },
            { value: "t", label: "Target" },
          ]}
          onChange={(n) => {
            step = n;
            setV(n as typeof v);
          }}
        />
      );
    }
    render(<Harness />);
    await user.selectOptions(screen.getByLabelText("How far"), "some");
    await user.selectOptions(screen.getByLabelText("Move"), "t");
    await user.click(screen.getByLabelText("It may change places with a card of the same player"));
    expect(step).toEqual({ do: "moveOnBoard", target: "t", spaces: 1, swap: true });
    await user.selectOptions(screen.getByLabelText("How far"), "any");
    expect(step).toEqual({ do: "moveOnBoard", target: "t", swap: true });
    const words = (a: Partial<Ability>) => describeAbility({ id: "a", name: "", trigger: { event: "movedOnBoard", source: { who: "this" } }, steps: [], ...a } as Ability, { snap: s, library: [] });
    expect(words({ steps: [{ do: "moveOnBoard", spaces: 2 }] })).toBe("When this card moves on the board: move this card up to 2 spaces along the lanes.");
    expect(
      words({
        targets: [{ key: "t", filter: { owner: "opponent", near: { how: "opposite" } } }],
        steps: [{ do: "moveOnBoard", target: "t" }],
      }),
    ).toContain("one enemy card opposite this card");
    expect(words({ condition: { type: "matching", filter: { owner: "opponent", lane: 1 }, comparison: "exactly", count: 0 }, steps: [{ do: "moveOnBoard" }] })).toContain("if there is no enemy card in Left");
  });
});

const card = (instance: number, name: string, owner: number, place?: MatchCardView["place"]) => ({ instance, name, owner, controller: owner, place, attachedTo: null, values: {}, keywords: [], counters: {}, activated: [] }) as unknown as MatchCardView;
const zone = (owner: number | null, cards: MatchCardView[]) => ({ zone: "field", name: "Field", role: "play", owner, visibility: "public", count: cards.length, cards }) as MatchZoneView;
const boardView = (over: Partial<MatchView>) =>
  ({
    board: { layout: "lanes", zone: "field", columns: 3, rows: 2, names: ["Left", "Lane 2", "Right"] },
    players: [{ index: 0 }, { index: 1 }],
    status: { type: "playing" },
    zones: [],
    activePlayer: 0,
    choice: null,
    ...over,
  }) as unknown as MatchView;
const player = (p: number) => `Player ${p + 1}`;

describe("the board at the table", () => {
  it("is turned for the viewer", () => {
    const b = { layout: "grid" as const, zone: "f", columns: 3, rows: 2, names: [] };
    const corner = (seat: number) => spaceRows(b, seat, null).at(-1)![0];
    // Bottom left as each seat sees it.
    expect([0, 1, 2, 3].map(corner)).toEqual([
      { column: 0, row: 1 },
      { column: 2, row: 0 },
      { column: 0, row: 0 },
      { column: 2, row: 1 },
    ]);
    const l = { ...b, layout: "lanes" as const };
    expect(spaceRows(l, 0, 0)[0][0]).toEqual({ column: 0, row: 0, side: 0 });
    expect(spaceRows(l, 0, 1).at(-1)![0]).toEqual({ column: 0, row: 0, side: 1 });
  });

  it("puts cards on their spaces, attached cards under them, and the rest below", () => {
    const knight = card(1, "Knight", 0, { column: 2, row: 0, side: 0 });
    const sword = { ...card(2, "Sword", 0), attachedTo: 1 };
    const relic = card(3, "Relic", 0);
    const view = boardView({ zones: [zone(0, [knight, sword, relic])] });
    render(<BoardCards view={view} z={view.zones[0]} seat={0} playerName={player} renderCard={(c) => <li key={c.instance}>{c.name}</li>} />);
    const space = within(screen.getByRole("group", { name: "Right, space 1 of Player 1" }));
    expect(space.getAllByRole("listitem").map((x) => x.textContent)).toEqual(["Knight", "Sword"]);
    expect(space.queryByText("Relic")).toBeNull();
    expect(screen.getByText("Relic")).toBeInTheDocument();
  });

  it("draws a grid made of each player's zone once", () => {
    const view = boardView({ board: { layout: "grid", zone: "field", columns: 2, rows: 2, names: [] }, zones: [zone(0, [card(1, "A", 0)]), zone(1, [card(2, "B", 1)])] });
    expect(tableZones(view)).toMatchObject([{ owner: null, count: 2 }]);
  });

  it("asks for a space on a small board", async () => {
    const user = userEvent.setup();
    const pick = vi.fn();
    const spaces = [{ column: 1, row: 0, side: 0 }, null];
    const choice = { player: 0, prompt: "Move", min: 1, max: 1, spaces, options: [{ type: "label", index: 0, label: "Lane 2" }, { type: "label", index: 1, label: "Stay" }] } as MatchView["choice"] & object;
    const view = boardView({ choice, zones: [zone(0, [card(1, "Knight", 0, { column: 0, row: 0, side: 0 })])] });
    render(<SpacePicker view={view} choice={choice} playerName={player} onPick={pick} />);
    expect(screen.getByRole("button", { name: "Left, space 1 of Player 1: Knight" })).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "Lane 2, space 1 of Player 1" }));
    await user.click(screen.getByRole("button", { name: "Stay" }));
    expect(pick.mock.calls).toEqual([[0], [1]]);
  });
});

describe("fighting at the table", () => {
  const cards = [card(1, "Knight", 0), card(2, "Knight", 0), card(3, "Ogre", 1), card(4, "Imp", 1)];
  const base = { zones: [zone(0, cards.slice(0, 2)), zone(1, cards.slice(2))] };
  const at = (p: number) => ({ type: "player" as const, player: p });
  const on = (i: number) => ({ type: "card" as const, instance: i });

  it("picks attackers from the panel, the card details and by dragging", async () => {
    const user = userEvent.setup();
    const act = vi.fn();
    const view = boardView({ ...base, combat: { player: 0, attack: [{ instance: 1, targets: [at(1), on(3)] }, { instance: 2, targets: [at(1)] }], block: [], fightOn: false } });
    const { rerender } = render(<FightPanel view={view} act={act} />);
    await user.selectOptions(screen.getByLabelText("Knight (#1) attacks"), "Ogre");
    expect(act).toHaveBeenLastCalledWith({ type: "attack", instance: 1, target: on(3) }, 0);
    expect(screen.queryByRole("button")).toBeNull();
    rerender(<FightButtons card={cards[1]} view={view} act={act} />);
    await user.click(screen.getByRole("button", { name: "Player 2" }));
    expect(act).toHaveBeenLastCalledWith({ type: "attack", instance: 2, target: at(1) }, 0);
    expect(fightDrop(view, 1, on(3))).toEqual({ type: "attack", instance: 1, target: on(3) });
    expect(fightDrop(view, 2, on(3))).toBeNull();
    const going = { ...view, combat: { ...view.combat!, fightOn: true }, fight: { player: 0, step: "attackers" as const, waitsFor: 0, attacks: [{ attacker: 1, target: at(1), blockers: [], blocked: false, power: 2, split: [] }] } };
    rerender(<FightPanel view={going} act={act} />);
    expect(fightBadge(going, 1)).toBe("attacks Player 2");
    await user.selectOptions(screen.getByLabelText("Knight (#1) attacks"), "Doesn't attack");
    expect(act).toHaveBeenLastCalledWith({ type: "attack", instance: 1, target: null }, 0);
    await user.click(screen.getByRole("button", { name: "Attack" }));
    expect(act).toHaveBeenLastCalledWith({ type: "fightOn" }, 0);
  });

  it("picks blockers and splits damage", async () => {
    const user = userEvent.setup();
    const act = vi.fn();
    const strike = { attacker: 1, target: at(1), blockers: [3, 4], blocked: true, power: 5, split: [3, 2] };
    const blocking = boardView({ ...base, combat: { player: 1, attack: [], block: [{ instance: 3, attackers: [1] }], fightOn: true }, fight: { player: 0, step: "blockers", waitsFor: 1, attacks: [{ ...strike, blockers: [], blocked: false }] } });
    const { rerender } = render(<FightPanel view={blocking} act={act} />);
    expect(screen.getByRole("button", { name: "No blocks" })).toBeInTheDocument();
    await user.selectOptions(screen.getByLabelText("Ogre blocks"), "Knight");
    expect(act).toHaveBeenLastCalledWith({ type: "block", instance: 3, attacker: 1 }, 1);
    // The other player only sees who is waited for.
    rerender(<FightPanel view={{ ...blocking, combat: { player: 0, attack: [], block: [], fightOn: false } }} act={act} />);
    expect(screen.getByText("Waiting for Player 2.")).toBeInTheDocument();
    const split = boardView({ ...base, combat: { player: 0, attack: [], block: [], fightOn: true }, fight: { player: 0, step: "split", waitsFor: 0, attacks: [strike] } });
    rerender(<FightPanel view={split} act={act} />);
    const ogre = screen.getByLabelText("To Ogre");
    await user.clear(ogre);
    await user.type(ogre, "4");
    expect(screen.getByRole("button", { name: "Split it like this" })).toBeDisabled();
    const imp = screen.getByLabelText("To Imp");
    await user.clear(imp);
    await user.type(imp, "1");
    await user.click(screen.getByRole("button", { name: "Split it like this" }));
    expect(act).toHaveBeenLastCalledWith({ type: "splitDamage", attacker: 1, amounts: [4, 1] }, 0);
  });
});
