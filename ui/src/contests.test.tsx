import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Ability, Step } from "./api/types";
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

const snap = demoSnapshot();
const mana = snap.resources[0];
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

describe("bidding", () => {
  it("builds a secret bid whose steps use the winner and the winning bid", async () => {
    const user = userEvent.setup();
    let value: Ability[] = [];
    render(<Harness initial={[ability([draw(1)])]} onValue={(v) => (value = v)} />);
    await user.click(screen.getByRole("button", { name: /Ability 1/ }));
    await user.selectOptions(steps().getByLabelText("Step"), "bid");
    expect(value[0].steps[0]).toEqual({ do: "bid", key: "bid1", resource: mana.id, secret: true, then: [] });
    expect(abilityHints(value[0])).toEqual(['A "players bid" step needs at least one step.']);
    await user.selectOptions(steps().getByLabelText("A tie"), "nobody");
    await user.selectOptions(steps().getByLabelText("Who pays"), "all");
    await user.click(steps().getAllByRole("button", { name: "Add step" })[0]);
    await user.selectOptions(steps().getByLabelText("Effect"), "cardforge.draw");
    await user.selectOptions(steps().getByLabelText("On"), "bid1");
    await user.selectOptions(steps().getByLabelText("Cards comes from"), "result");
    expect(value[0].steps[0]).toEqual({ do: "bid", key: "bid1", resource: mana.id, secret: true, tie: "nobody", allPay: true, then: [{ ...draw({ $result: "bid1" }), target: "bid1" }] });
    expect(within(steps().getByLabelText("On")).getByRole("option", { name: "The other bidders (bid1)" })).toBeInTheDocument();
    expect(abilityHints(value[0])).toEqual([]);
    // Raising in turn has no ties.
    await user.selectOptions(steps().getByLabelText("How"), "open");
    expect(value[0].steps[0]).toMatchObject({ tie: undefined, secret: undefined });
  });

  it("says what happens in words", () => {
    expect(text([{ do: "bid", key: "b", resource: mana.id, secret: true, tie: "controller", then: [{ ...draw(2), target: "b" } as Step], else: [draw(1)] }])).toBe(
      `each player bids ${mana.name} in secret, the winner pays their bid, you win ties; when someone wins, the winner draws 2 cards; if nobody wins, you draw 1 card`,
    );
    expect(text([{ do: "bid", key: "b", resource: mana.id, min: 2, then: [draw(1)] }])).toContain("going up until everyone else passes (at least 2)");
  });
});

describe("voting", () => {
  it("builds a vote whose options use the players who voted for them", async () => {
    const user = userEvent.setup();
    let value: Ability[] = [];
    render(<Harness initial={[ability([draw(1)])]} onValue={(v) => (value = v)} />);
    await user.click(screen.getByRole("button", { name: /Ability 1/ }));
    await user.selectOptions(steps().getByLabelText("Step"), "vote");
    await user.clear(steps().getByLabelText("Option 1 label"));
    expect(abilityHints(value[0])).toEqual(["Every option of a vote needs a name."]);
    await user.type(steps().getByLabelText("Option 1 label"), "Feast");
    await user.selectOptions(steps().getByLabelText("How"), "secret");
    await user.click(steps().getAllByRole("button", { name: "Add step" })[0]);
    await user.selectOptions(steps().getAllByLabelText("Step")[1], "forEach");
    expect(value[0].steps[0]).toEqual({ do: "vote", key: "vote1", secret: true, options: [{ label: "Feast", steps: [{ do: "forEach", target: "vote1", steps: [] }] }, { label: "Option 2", steps: [] }] });
    await user.click(steps().getByRole("button", { name: "Add option" }));
    expect(steps().getAllByRole("button", { name: /Remove option/ })).toHaveLength(3);
    expect(text(value[0].steps)).toContain("each player votes in secret, and the option with most votes happens");
  });
});
