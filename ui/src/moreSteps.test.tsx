import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Ability, MatchCardView, MatchView, Step } from "./api/types";
import { demoSnapshot } from "./test/demoSnapshot";
import { effectLibrary } from "./test/effectLibrary";

const mockApi = vi.hoisted(() => ({ effectLibrary: vi.fn(), listCards: vi.fn() }));
vi.mock("./api/client", async (orig) => {
  const actual = await orig<typeof import("./api/client")>();
  return { ...actual, api: mockApi };
});

import { AbilityListEditor, abilityHints } from "./effects/AbilityEditor";
import { describeAbility } from "./effects/describe";
import { reloadEffectLibrary } from "./effects/library";
import { RememberedLine, WaitingList } from "./table/waiting";

const snap = demoSnapshot();
const FIRE = snap.elements.find((e) => e.name === "Fire")!.id;
const WATER = snap.elements.find((e) => e.name === "Water")!.id;
const ctx = { snap, library: effectLibrary };

beforeEach(() => {
  Object.values(mockApi).forEach((f) => f.mockReset());
  mockApi.effectLibrary.mockResolvedValue(effectLibrary);
  mockApi.listCards.mockResolvedValue([]);
  reloadEffectLibrary();
});

const ability = (steps: Step[], more: Partial<Ability> = {}): Ability => ({ id: "a", trigger: { event: "activated" }, steps, ...more });
const draw = (count: unknown): Step => ({ do: "effect", effect: "cardforge.draw", params: { count } });
const text = (steps: Step[], more: Partial<Ability> = {}) => describeAbility(ability(steps, more), ctx).replace(/^Activate: /, "").replace(/\.$/, "");

function Harness({ initial, onValue }: { initial: Ability[]; onValue: (v: Ability[]) => void }) {
  const [v, setV] = useState(initial);
  return (
    <AbilityListEditor
      value={v}
      onChange={(n) => {
        setV(n);
        onValue(n);
      }}
      snap={snap}
      label="Abilities"
    />
  );
}
const steps = () => within(screen.getByRole("group", { name: "Do" }));

describe("dice and random tables", () => {
  it("rolls dice and uses the result in a later step and an if", async () => {
    const user = userEvent.setup();
    let value: Ability[] = [];
    render(<Harness initial={[ability([draw(1), draw(1)])]} onValue={(v) => (value = v)} />);
    await user.click(screen.getByRole("button", { name: /Ability 1/ }));
    await user.selectOptions(steps().getAllByLabelText("Step")[0], "rollDice");
    expect(value[0].steps[0]).toEqual({ do: "rollDice", key: "roll1", count: 1, sides: 6 });
    await user.selectOptions(steps().getByLabelText("What counts"), "highest");
    await user.selectOptions(steps().getByLabelText("Cards comes from"), "result");
    expect(value[0].steps).toEqual([
      { do: "rollDice", key: "roll1", count: 1, sides: 6, keep: "highest" },
      { do: "effect", effect: "cardforge.draw", params: { count: { $result: "roll1" } } },
    ]);
    await user.selectOptions(steps().getAllByLabelText("Step")[1], "if");
    await user.selectOptions(steps().getAllByLabelText("Condition")[0], "result");
    expect(value[0].steps[1]).toEqual({ do: "if", condition: { type: "result", key: "roll1", comparison: "atLeast", value: 4 }, then: [] });
  });

  it("does not offer results before an ability makes one", async () => {
    const user = userEvent.setup();
    render(<Harness initial={[ability([draw(1)])]} onValue={() => {}} />);
    await user.click(screen.getByRole("button", { name: /Ability 1/ }));
    const from = steps().getByLabelText("Cards comes from");
    expect(within(from).queryByRole("option", { name: /result/ })).toBeNull();
    expect(within(from).queryByRole("option", { name: /remembers/ })).toBeNull();
  });

  it("edits the rows of a table and shows their chances", async () => {
    const user = userEvent.setup();
    let value: Ability[] = [];
    render(<Harness initial={[ability([{ do: "randomTable", rows: [{ label: "Gold", weight: 3, steps: [] }, { label: "Trap", weight: 1, steps: [draw(1)] }] }])]} onValue={(v) => (value = v)} />);
    await user.click(screen.getByRole("button", { name: /Ability 1/ }));
    expect(steps().getByText("75%")).toBeInTheDocument();
    await user.click(steps().getByRole("button", { name: "Add row" }));
    await user.click(steps().getByRole("button", { name: "Remove row 1" }));
    await user.type(steps().getByLabelText("Result name (optional)"), "Row No");
    expect(value[0].steps[0]).toEqual({
      do: "randomTable",
      key: "row_no",
      rows: [
        { label: "Trap", weight: 1, steps: [draw(1)] },
        { label: "Row 3", weight: 1, steps: [] },
      ],
    });
  });

  it("reads them in plain words", () => {
    expect(text([{ do: "rollDice", key: "r", count: 1, sides: 6 }, draw({ $result: "r" })])).toBe("roll a 6-sided die, then you draw the r result cards");
    expect(text([{ do: "rollDice", key: "hit", count: 2, sides: 20, keep: "highest", plus: -1 }])).toBe("roll 2 20-sided dice, keeping the highest and subtract 1");
    expect(text([{ do: "randomTable", rows: [{ label: "Gold", weight: 3, steps: [draw(2)] }, { label: "Nothing", steps: [] }] }])).toBe('one of these happens at random: "Gold" (75%): you draw 2 cards; or "Nothing" (25%): do nothing');
  });
});

describe("repeat", () => {
  it("switches between a number, a condition and as often as you want", async () => {
    const user = userEvent.setup();
    let value: Ability[] = [];
    render(<Harness initial={[ability([{ do: "repeat", times: 3, steps: [draw(1)] }])]} onValue={(v) => (value = v)} />);
    await user.click(screen.getByRole("button", { name: /Ability 1/ }));
    await user.selectOptions(steps().getByLabelText("How often"), "until");
    const until = value[0].steps[0];
    expect(until.do === "repeat" && until.until?.type).toBe("cardCount");
    expect(until.do === "repeat" && until.times).toBeUndefined();
    await user.click(steps().getByRole("checkbox", { name: "Also check it before the first time" }));
    expect(value[0].steps[0]).toMatchObject({ checkFirst: true });
    await user.selectOptions(steps().getByLabelText("How often"), "ask");
    expect(value[0].steps[0]).toEqual({ do: "repeat", ask: true, steps: [draw(1)] });
  });

  it("reads in plain words and warns when empty", () => {
    expect(text([{ do: "repeat", times: 3, steps: [draw(1)] }])).toBe("do this 3 times: you draw 1 card");
    expect(text([{ do: "repeat", times: { $result: "roll1" }, steps: [draw(1)] }])).toBe("do this as many times as the roll1 result: you draw 1 card");
    expect(text([{ do: "repeat", ask: true, max: 5, steps: [draw(1)] }])).toBe("do this, then again as often as you want (at most 5 times): you draw 1 card");
    expect(text([{ do: "repeat", until: { type: "result", key: "r", comparison: "atLeast", value: 6 }, steps: [{ do: "rollDice", key: "r" }] }])).toBe("repeat this until the r result is at least 6: roll a 6-sided die");
    expect(abilityHints(ability([{ do: "repeat", times: 2, steps: [] }])).join()).toContain('"repeat"');
  });
});

describe("later", () => {
  it("sets the moment", async () => {
    const user = userEvent.setup();
    let value: Ability[] = [];
    render(<Harness initial={[ability([{ do: "later", when: { event: "turnStarts", whose: "self" }, steps: [draw(1)] }])]} onValue={(v) => (value = v)} />);
    await user.click(screen.getByRole("button", { name: /Ability 1/ }));
    await user.selectOptions(steps().getByLabelText("Which one"), "1");
    await user.selectOptions(steps().getByLabelText("When"), "phaseStarts");
    expect(value[0].steps[0]).toEqual({ do: "later", when: { event: "phaseStarts", phase: snap.rules.phases[0].id, whose: "self", skip: 1 }, steps: [draw(1)] });
    await user.selectOptions(steps().getByLabelText("When"), "turnEnds");
    await user.selectOptions(steps().getByLabelText("Which one"), "0");
    expect(value[0].steps[0]).toEqual({ do: "later", when: { event: "turnEnds", whose: "self" }, steps: [draw(1)] });
  });

  it("reads in plain words", () => {
    expect(text([{ do: "later", when: { event: "turnStarts", whose: "self" }, steps: [draw(1)] }])).toBe("at the start of your next turn, you draw 1 card");
    expect(text([{ do: "later", when: { event: "turnEnds" }, steps: [draw(1)] }])).toBe("at the end of this turn, you draw 1 card");
    expect(text([{ do: "later", when: { event: "turnEnds", whose: "opponent", skip: 1, times: 3 }, steps: [draw(1)] }])).toBe("the second time your opponent's turn ends (3 times), you draw 1 card");
  });
});

describe("remembered choices", () => {
  const remember: Step = { do: "remember", key: "color", what: { kind: "element", options: [FIRE, WATER] } };

  it("offers what one ability remembers to the card's other abilities", async () => {
    const user = userEvent.setup();
    let value: Ability[] = [];
    render(
      <Harness
        initial={[
          { ...ability([remember]), name: "Pick" },
          { ...ability([draw(1)]), id: "b", name: "Use", condition: { type: "remembers", key: "color" } },
        ]}
        onValue={(v) => (value = v)}
      />,
    );
    await user.click(screen.getByRole("button", { name: /▸ Use$/ }));
    await user.selectOptions(steps().getByLabelText("Cards comes from"), "memory");
    expect(value[1].steps[0]).toEqual(draw({ $memory: "color" }));
    await user.click(screen.getByRole("button", { name: "Add target" }));
    const choose = screen.getByRole("group", { name: "Choose" });
    await user.selectOptions(within(choose).getByLabelText("Matches what this card remembers"), "color");
    expect(value[1].targets![0].filter).toMatchObject({ memory: { key: "color" } });
  });

  it("changes what is remembered and who picks", async () => {
    const user = userEvent.setup();
    let value: Ability[] = [];
    render(<Harness initial={[ability([remember])]} onValue={(v) => (value = v)} />);
    await user.click(screen.getByRole("button", { name: /Ability 1/ }));
    await user.selectOptions(steps().getByLabelText("Who picks"), "random");
    await user.click(within(steps().getByRole("group", { name: "Offered" })).getByRole("checkbox", { name: "Water" }));
    expect(value[0].steps[0]).toEqual({ do: "remember", key: "color", what: { kind: "element", options: [FIRE], chooser: "random" } });
    await user.selectOptions(steps().getByLabelText("Remember"), "number");
    expect(value[0].steps[0]).toEqual({ do: "remember", key: "color", what: { kind: "number", min: 1, max: 6 } });
    await user.selectOptions(steps().getByLabelText("Remember"), "nothing");
    expect(value[0].steps[0]).toEqual({ do: "remember", key: "color", what: { kind: "nothing" } });
  });

  it("reads in plain words", () => {
    expect(text([remember])).toBe("choose Fire or Water as this card's color");
    expect(text([{ do: "remember", key: "prey", what: { kind: "targets", of: "opponent" } }])).toBe("remember your opponent as this card's prey");
    expect(text([{ do: "effect", effect: "cardforge.destroy", target: "memory:prey" }])).toBe("destroy the remembered prey");
    expect(text([draw(1)], { condition: { type: "matchesMemory", key: "color", subject: "this" } })).toContain("this card matches the remembered color");
  });
});

describe("on the table", () => {
  it("shows what waits and what a card remembers", () => {
    const card = { instance: 4, name: "Phoenix", hidden: false, memory: [{ key: "color", text: "Fire" }] } as unknown as MatchCardView;
    const view = { zones: [{ cards: [card] }], later: [{ id: 1, controller: 1, source: 4, cardId: "x", ability: "Rebirth", when: "at the start of Player 2's next turn" }, { id: 2, controller: 0, source: null, cardId: null, ability: "", when: "at the end of the next turn" }] } as unknown as MatchView;
    render(
      <>
        <WaitingList view={view} />
        <RememberedLine card={card} />
      </>,
    );
    expect(screen.getByText("Phoenix (Rebirth): at the start of Player 2's next turn")).toBeInTheDocument();
    expect(screen.getByText("Player 1's card: at the end of the next turn")).toBeInTheDocument();
    expect(screen.getByText("color: Fire")).toBeInTheDocument();
  });
});
