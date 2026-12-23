import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Ability, GameRules, MatchStateDef, MatchView } from "./api/types";
import { demoSnapshot } from "./test/demoSnapshot";
import { effectLibrary } from "./test/effectLibrary";

const mockApi = vi.hoisted(() => ({ effectLibrary: vi.fn(), listCards: vi.fn(), saveRules: vi.fn() }));
vi.mock("./api/client", async (orig) => {
  const actual = await orig<typeof import("./api/client")>();
  return { ...actual, api: mockApi };
});

import { AbilityListEditor } from "./effects/AbilityEditor";
import { describeAbility } from "./effects/describe";
import { reloadEffectLibrary } from "./effects/library";
import { STATE_STARTS, StatesEditor } from "./setup/StatesEditor";
import { StatesBar } from "./table/states";

const snap = demoSnapshot();
const weather = STATE_STARTS[0].make();
const threat = STATE_STARTS[2].make();
const withStates = { ...snap, rules: { ...snap.rules, states: [weather, threat] } };

beforeEach(() => {
  localStorage.clear();
  Object.values(mockApi).forEach((f) => f.mockReset());
  mockApi.effectLibrary.mockResolvedValue(effectLibrary);
  mockApi.listCards.mockResolvedValue([]);
  reloadEffectLibrary();
});

function Rules({ onValue }: { onValue: (s: MatchStateDef[] | undefined) => void }) {
  const [rules, setRules] = useState<GameRules>(snap.rules);
  return (
    <StatesEditor
      rules={rules}
      snap={snap}
      onChange={(states) => {
        setRules({ ...rules, states });
        onValue(states);
      }}
    />
  );
}

function Card({ onValue, s = withStates }: { onValue: (v: Ability[]) => void; s?: typeof snap }) {
  const [v, setV] = useState<Ability[]>([]);
  return (
    <AbilityListEditor
      value={v}
      snap={s}
      onChange={(n) => {
        setV(n);
        onValue(n);
      }}
    />
  );
}

describe("match states in the rules", () => {
  it("adds one, gives a value an ability for everyone, and removes it again", async () => {
    const user = userEvent.setup();
    let value: MatchStateDef[] | undefined;
    render(<Rules onValue={(v) => (value = v)} />);
    await user.click(screen.getByRole("button", { name: "Weather" }));
    await user.click(screen.getByRole("button", { name: "Weather" }));
    expect(value!.map((s) => [s.id, s.name])).toEqual([
      ["weather", "Weather"],
      ["weather_2", "Weather 2"],
    ]);
    await user.click(screen.getByRole("button", { name: "Remove Weather 2" }));
    await user.click(screen.getByText("Rain", { selector: "summary" }));
    const rain = within(screen.getByRole("group", { name: "Abilities of Rain" }));
    expect(rain.queryByRole("button", { name: /shared ability/ })).toBeNull();
    await user.click(rain.getByRole("button", { name: "Add ability" }));
    expect(value![0].values![1].abilities![0].trigger).toEqual({ event: "turnStarts", whose: "any" });
    const triggers = within(rain.getByLabelText("Trigger")).getAllByRole("option").map((o) => o.textContent);
    expect(triggers.some((t) => t!.startsWith("Activated"))).toBe(false);
    await user.selectOptions(rain.getByLabelText("Trigger"), "entersZone");
    expect(value![0].values![1].abilities![0].trigger).toMatchObject({ event: "entersZone", source: { who: "any" } });
    expect(rain.queryByLabelText("Which card")).toBeNull();
    await user.click(rain.getByRole("button", { name: "Add step" }));
    expect(within(rain.getByLabelText("On")).queryByText("This card")).toBeNull();
    expect(within(rain.getByLabelText("On")).getByText("The card that triggered it")).toBeInTheDocument();
    await user.selectOptions(rain.getByLabelText("Step"), "setState");
    expect(value![0].values![1].abilities![0].steps[0]).toEqual({ do: "setState", state: "weather", change: { kind: "value", value: "clear" } });
    await user.click(screen.getByRole("button", { name: "Remove Weather" }));
    expect(value).toBeUndefined();
  });

  it("renames a value's key with its name until it is saved, and keeps keys apart", async () => {
    const user = userEvent.setup();
    let value: MatchStateDef[] | undefined;
    render(<Rules onValue={(v) => (value = v)} />);
    await user.click(screen.getByRole("button", { name: "Weather" }));
    await user.click(screen.getByText("Rain", { selector: "summary" }));
    const names = screen.getAllByLabelText("Value name");
    await user.clear(names[1]);
    await user.type(names[1], "Storm");
    expect(value![0].values!.map((v) => v.id)).toEqual(["clear", "storm_2", "storm"]);
    await user.selectOptions(screen.getByLabelText("It is"), "number");
    expect(value![0]).toEqual({ id: "weather", name: "Weather", start: 0 });
  });
});

describe("match states in abilities", () => {
  it("offers them only in games that have some", async () => {
    const user = userEvent.setup();
    render(<Card onValue={() => {}} s={snap} />);
    await user.click(screen.getByRole("button", { name: "Add ability" }));
    expect(screen.queryByText("When a match state changes")).toBeNull();
    await user.click(screen.getByRole("button", { name: "Add step" }));
    expect(screen.queryByText("Change a match state")).toBeNull();
  });

  it("builds a trigger, a condition, a step and an amount, and puts them in words", async () => {
    const user = userEvent.setup();
    let value: Ability[] = [];
    render(<Card onValue={(v) => (value = v)} />);
    await user.click(screen.getByRole("button", { name: "Add ability" }));
    await user.selectOptions(screen.getByLabelText("Trigger"), "stateChanged");
    await user.selectOptions(screen.getByLabelText("Becomes"), "rain");
    await user.click(screen.getByRole("button", { name: "Add a condition" }));
    await user.selectOptions(screen.getByLabelText("Condition"), "matchState");
    await user.selectOptions(within(screen.getByRole("group", { name: "If" })).getByLabelText("State"), "threat");
    await user.click(screen.getByRole("button", { name: "Add step" }));
    await user.selectOptions(screen.getByLabelText("Step"), "setState");
    await user.selectOptions(screen.getByLabelText("Change it"), "next");
    await user.click(screen.getByRole("button", { name: "Add step" }));
    const step = screen.getAllByLabelText("Step")[1];
    await user.selectOptions(step, "effect");
    await user.selectOptions(screen.getByLabelText("Effect"), "cardforge.draw");
    await user.selectOptions(screen.getByLabelText(/comes from$/), "state");
    await user.selectOptions(screen.getByLabelText(/: match state$/), "threat");
    expect(value[0]).toMatchObject({
      trigger: { event: "stateChanged", state: "weather", value: "rain" },
      condition: { type: "matchState", state: "threat", comparison: "atLeast", amount: 1 },
      steps: [
        { do: "setState", state: "weather", change: { kind: "next" } },
        { do: "effect", effect: "cardforge.draw", params: { count: { $state: "threat" } } },
      ],
    });
    expect(describeAbility(value[0], { snap: withStates, library: effectLibrary })).toBe(
      "When the Weather becomes Rain, if the Threat is at least 1: move the Weather on to the next one, then you draw the Threat cards.",
    );
  });
});

it("shows the states of a match, and lets a tester change them", async () => {
  const user = userEvent.setup();
  const act = vi.fn();
  const view = { states: [{ id: "threat", name: "Threat", number: 3, text: "3", description: "Rises every round." }] } as unknown as MatchView;
  const { rerender } = render(<StatesBar view={view} />);
  expect(screen.getByRole("listitem")).toHaveTextContent("Threat 3");
  expect(screen.getByRole("listitem")).toHaveAttribute("title", "Rises every round.");
  expect(screen.queryByRole("button")).toBeNull();
  rerender(<StatesBar view={view} act={act} />);
  await user.click(screen.getByRole("button", { name: "Move Threat on" }));
  expect(act).toHaveBeenCalledWith({ type: "setState", state: "threat", value: 4 });
  rerender(<StatesBar view={{} as MatchView} act={act} />);
  expect(screen.queryByRole("list")).toBeNull();
});
