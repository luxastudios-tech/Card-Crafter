import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Ability, Card, Condition } from "./api/types";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";
import { effectLibrary } from "./test/effectLibrary";

const mockApi = vi.hoisted(() => ({ effectLibrary: vi.fn(), listCards: vi.fn() }));
vi.mock("./api/client", async (orig) => {
  const actual = await orig<typeof import("./api/client")>();
  return { ...actual, api: mockApi };
});

import { cardsChanged } from "./api/client";
import { AbilityListEditor } from "./effects/AbilityEditor";
import { describeAbility } from "./effects/describe";
import { reloadEffectLibrary } from "./effects/library";
import { ConditionEditor } from "./setup/ConditionEditor";

const snap = demoSnapshot();
const UNIT = snap.cardTypes.find((t) => t.name === "Unit")!.id;
const ENERGY = snap.resources.find((r) => r.name === "Energy")!.id;
const HEALTH = snap.resources.find((r) => r.name === "Health")!.id;
const ctx = { snap, library: effectLibrary };

const example: Ability = {
  abilityVersion: 1,
  id: "a1",
  name: "",
  trigger: { event: "played", source: { who: "this" } },
  condition: { type: "cardCount", zone: "field", owner: "opponent", cardTypeId: UNIT, elementId: null, comparison: "atLeast", count: 1 },
  targets: [{ key: "target1", kind: "card", filter: { owner: "opponent", cardTypeId: UNIT }, count: { min: 1, max: 1 }, chooser: "controller" }],
  steps: [{ do: "effect", effect: "cardforge.damage", params: { amount: 3, field: "health" }, target: "target1" }],
};

beforeEach(() => {
  Object.values(mockApi).forEach((f) => f.mockReset());
  mockApi.effectLibrary.mockResolvedValue(effectLibrary);
  mockApi.listCards.mockResolvedValue([]);
  reloadEffectLibrary();
});

describe("plain-language preview", () => {
  it("describes the plan's example ability", () => {
    expect(describeAbility(example, ctx)).toBe("When this card is played, if your opponent controls a Unit: deal 3 damage to one enemy Unit.");
  });

  it("describes players, keyword values, durations, branches and activated costs", () => {
    const a: Ability = {
      id: "a2",
      trigger: { event: "activated", oncePerTurn: true },
      cost: { resources: { [ENERGY]: 2 } },
      steps: [
        { do: "effect", effect: "cardforge.draw", params: { count: 2 } },
        { do: "effect", effect: "cardforge.damage", params: { amount: { $param: "amount" }, resource: HEALTH }, target: "opponent" },
        {
          do: "if",
          condition: { type: "turnOf", owner: "self" },
          then: [{ do: "effect", effect: "cardforge.modify-value", params: { field: "attack", amount: 1, duration: { type: "endOfTurn" } } }],
        },
      ],
    };
    const text = describeAbility(a, { ...ctx, params: [{ key: "amount", label: "Amount", kind: "number" }] });
    expect(text).toBe(
      "Activate (once per turn) (pay 2 Energy): you draw 2 cards, then deal [Amount] damage to your opponent's Health, then if it is your turn, give this card +1 Attack until end of turn.",
    );
  });

  it("names custom effects with their settings", () => {
    const a: Ability = { id: "a3", trigger: { event: "turnStarts", whose: "self" }, steps: [{ do: "effect", effect: "pixxel.burn", params: { amount: 2 } }] };
    expect(describeAbility(a, ctx)).toBe("At the start of your turn: pixxel.burn (amount 2).");
  });
});

function Harness({ initial, onValue }: { initial: Ability[]; onValue: (a: Ability[]) => void }) {
  const [v, setV] = useState(initial);
  return (
    <AbilityListEditor
      value={v}
      snap={snap}
      onChange={(n) => {
        setV(n);
        onValue(n);
      }}
    />
  );
}

describe("ability builder", () => {
  it("builds the example ability visually", async () => {
    const user = userEvent.setup();
    let value: Ability[] = [];
    render(<Harness initial={[]} onValue={(v) => (value = v)} />);
    await user.click(screen.getByRole("button", { name: "Add ability" }));
    // When: the default trigger is "this card is played".
    expect(screen.getByLabelText("Trigger")).toHaveValue("played");
    // If: your opponent controls a Unit.
    await user.click(screen.getByRole("button", { name: "Add a condition" }));
    const ifBlock = screen.getByRole("group", { name: "If" });
    await user.selectOptions(within(ifBlock).getByLabelText("Whose"), "opponent");
    await user.selectOptions(within(ifBlock).getByLabelText("Card type"), UNIT);
    // Choose: one enemy Unit.
    await user.click(screen.getByRole("button", { name: "Add target" }));
    const choose = screen.getByRole("group", { name: "Choose" });
    await user.selectOptions(within(choose).getByLabelText("Card type"), UNIT);
    // Do: deal 3 damage to it.
    await user.click(screen.getByRole("button", { name: "Add step" }));
    const doBlock = screen.getByRole("group", { name: "Do" });
    expect(await within(doBlock).findByLabelText("Effect")).toHaveValue("cardforge.damage");
    await user.selectOptions(within(doBlock).getByLabelText("On"), "target1");
    await user.type(within(doBlock).getByLabelText("Amount"), "3");
    await user.selectOptions(within(doBlock).getByLabelText("Card field (optional)"), "health");

    const a = value[0];
    expect(a.trigger).toEqual(example.trigger);
    expect(a.condition).toEqual(example.condition);
    expect(a.targets).toEqual(example.targets);
    expect(a.steps).toEqual(example.steps);
    expect(screen.getByLabelText("Ability preview")).toHaveTextContent("When this card is played, if your opponent controls a Unit: deal 3 damage to one enemy Unit.");
    await user.click(screen.getByRole("button", { name: "Use the preview as text" }));
    expect(value[0].text).toBe("When this card is played, if your opponent controls a Unit: deal 3 damage to one enemy Unit.");
  });

  it("watches for tagged cards and works from a chosen zone, such as a leader zone", async () => {
    const user = userEvent.setup();
    let value: Ability[] = [];
    render(<Harness initial={[]} onValue={(v) => (value = v)} />);
    await user.click(screen.getByRole("button", { name: "Add ability" }));
    // About this card: works wherever it is, so no zone to pick.
    expect(screen.queryByLabelText("Works while this card is in")).not.toBeInTheDocument();
    await user.selectOptions(screen.getByLabelText("Which card"), "mine");
    await user.type(screen.getByLabelText("Tag or subtype"), "Treasure");
    await user.selectOptions(screen.getByLabelText("Works while this card is in"), "command");
    expect(value[0].trigger).toEqual({ event: "played", source: { who: "mine", tag: "Treasure" } });
    expect(value[0].worksIn).toBe("command");
    expect(screen.getByLabelText("Ability preview")).toHaveTextContent("When one of your Treasure cards is played while this card is in the Leader zone");
  });

  it("shows a summary when closed and warns about effects that are not installed", async () => {
    const user = userEvent.setup();
    const missing: Ability = { id: "m1", trigger: { event: "played", source: { who: "this" } }, steps: [{ do: "effect", effect: "pixxel.gone", params: {} }] };
    render(<Harness initial={[example, missing]} onValue={() => {}} />);
    expect(screen.getByText("When this card is played, if your opponent controls a Unit: deal 3 damage to one enemy Unit.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /Ability 2/ }));
    expect(await screen.findByText(/"pixxel.gone" is not installed/)).toBeInTheDocument();
  });

  it("lets keyword values feed effect settings", async () => {
    const user = userEvent.setup();
    let value: Ability[] = [];
    function KW() {
      const [v, setV] = useState<Ability[]>([]);
      return (
        <AbilityListEditor
          value={v}
          snap={snap}
          keywordParams={[{ key: "amount", label: "Amount", kind: "number", default: 1 }]}
          onChange={(n) => {
            setV(n);
            value = n;
          }}
        />
      );
    }
    render(<KW />);
    await user.click(screen.getByRole("button", { name: "Add ability" }));
    await user.click(screen.getByRole("button", { name: "Add step" }));
    const doBlock = screen.getByRole("group", { name: "Do" });
    await within(doBlock).findByLabelText("Amount");
    await user.selectOptions(within(doBlock).getByLabelText("Amount comes from"), "param");
    expect(value[0].steps[0]).toMatchObject({ params: { amount: { $param: "amount" } } });
    expect(screen.getByLabelText("Ability preview")).toHaveTextContent("deal [Amount] damage");
  });
});

describe("editor feedback fixes", () => {
  it("removes a target or a step with the minus button", async () => {
    const user = userEvent.setup();
    let value: Ability[] = [];
    render(<Harness initial={[{ ...example, id: "x" }]} onValue={(v) => (value = v)} />);
    await user.click(screen.getByRole("button", { name: /Ability 1/ }));
    await user.click(screen.getByRole("button", { name: "Remove target target1" }));
    expect(value[0].targets).toBeUndefined();
    await user.click(screen.getByRole("button", { name: "Remove step" }));
    expect(value[0].steps).toEqual([]);
    await user.click(screen.getByRole("button", { name: "Remove condition" }));
    expect(value[0].condition).toBeUndefined();
    expect(screen.getByRole("button", { name: "Add target" })).toBeInTheDocument();
  });

  it("summons other cards by adding a target group from the On menu", async () => {
    const summon = { id: "cardforge.summon", name: "Summon", description: "Puts cards into play.", version: "1.0.0", source: "builtin" as const, kind: "action" as const, targets: "cards" as const, modifier: false, params: [{ key: "to", label: "To zone", kind: "zone", required: false }] };
    mockApi.effectLibrary.mockResolvedValue([...effectLibrary, summon]);
    reloadEffectLibrary();
    const user = userEvent.setup();
    let value: Ability[] = [];
    const start: Ability = { id: "s", trigger: { event: "played", source: { who: "this" } }, steps: [{ do: "effect", effect: "cardforge.summon", params: {} }] };
    render(<Harness initial={[start]} onValue={(v) => (value = v)} />);
    await user.click(screen.getByRole("button", { name: /Ability 1/ }));
    const doBlock = screen.getByRole("group", { name: "Do" });
    await within(doBlock).findByRole("option", { name: /Other cards/ });
    await user.selectOptions(within(doBlock).getByLabelText("On"), "__new_target");
    await user.selectOptions(within(doBlock).getByLabelText("To zone (optional)"), "field");
    expect(value[0].targets).toEqual([{ key: "target1", kind: "card", filter: { owner: "self", zone: "hand" }, count: { min: 1, max: 1 }, chooser: "controller" }]);
    expect(value[0].steps[0]).toEqual({ do: "effect", effect: "cardforge.summon", params: { to: "field" }, target: "target1" });
    expect(screen.getByLabelText("Ability preview")).toHaveTextContent("summon one card in your Hand to the Field");
  });

  it("summons a specific card, listing cards made after the editor was first opened", async () => {
    const summon = { id: "cardforge.summon", name: "Summon", description: "Puts cards into play.", version: "1.0.0", source: "builtin" as const, kind: "action" as const, targets: "cards" as const, modifier: false, params: [] };
    mockApi.effectLibrary.mockResolvedValue([...effectLibrary, summon]);
    reloadEffectLibrary();
    const user = userEvent.setup();
    let value: Ability[] = [];
    const start: Ability = { id: "s", trigger: { event: "played", source: { who: "this" } }, steps: [{ do: "effect", effect: "cardforge.summon", params: {} }] };
    mockApi.listCards.mockResolvedValue(demoCards());
    const first = render(<Harness initial={[start]} onValue={(v) => (value = v)} />);
    await user.click(screen.getByRole("button", { name: /Ability 1/ }));
    first.unmount();
    // A card created after that must show up the next time the editor opens.
    const mine: Card = { ...demoCards()[0], id: "my-dragon", name: "My Custom Dragon", isDemo: false };
    mockApi.listCards.mockResolvedValue([...demoCards(), mine]);
    render(<Harness initial={[start]} onValue={(v) => (value = v)} />);
    await user.click(screen.getByRole("button", { name: /Ability 1/ }));
    const doBlock = screen.getByRole("group", { name: "Do" });
    await within(doBlock).findByRole("option", { name: /Other cards/ });
    await user.selectOptions(within(doBlock).getByLabelText("On"), "__new_target");
    const choose = screen.getByRole("group", { name: "Choose" });
    await within(choose).findByRole("option", { name: "My Custom Dragon" });
    await user.selectOptions(within(choose).getByLabelText("Card"), "my-dragon");
    expect(value[0].targets?.[0].filter).toEqual({ owner: "self", zone: "hand", cardId: "my-dragon" });
    expect(screen.getByLabelText("Ability preview")).toHaveTextContent("My Custom Dragon");
  });

  it("updates the card list live when a card is saved elsewhere", async () => {
    const user = userEvent.setup();
    const start: Ability = { ...example, targets: [{ key: "target1", kind: "card", filter: { owner: "self" }, count: { min: 1, max: 1 }, chooser: "controller" }] };
    mockApi.listCards.mockResolvedValue(demoCards());
    render(<Harness initial={[start]} onValue={() => {}} />);
    await user.click(screen.getByRole("button", { name: /Ability 1/ }));
    const choose = screen.getByRole("group", { name: "Choose" });
    await within(choose).findByRole("option", { name: demoCards()[0].name });
    expect(within(choose).queryByRole("option", { name: "Brand New Card" })).toBeNull();
    mockApi.listCards.mockResolvedValue([...demoCards(), { ...demoCards()[0], id: "new", name: "Brand New Card" }]);
    cardsChanged();
    expect(await within(choose).findByRole("option", { name: "Brand New Card" })).toBeInTheDocument();
  });

  it("copies an ability from another card", async () => {
    const user = userEvent.setup();
    let value: Ability[] = [];
    const donor: Card = { ...demoCards().find((c) => c.cardTypeId === UNIT)!, id: "donor", name: "Donor", values: { abilities: [{ ...example, name: "Zap" }] } };
    mockApi.listCards.mockResolvedValue([donor]);
    render(<Harness initial={[]} onValue={(v) => (value = v)} />);
    await user.click(screen.getByRole("button", { name: "Copy ability from…" }));
    const box = screen.getByRole("group", { name: "Copy ability from another card" });
    await within(box).findByRole("option", { name: "Donor (1)" });
    await user.selectOptions(within(box).getByLabelText("Card"), "donor");
    expect(within(box).getByLabelText("Ability")).toHaveDisplayValue(/^Zap: When this card is played/);
    await user.click(within(box).getByRole("button", { name: "Copy this ability" }));
    expect(value).toHaveLength(1);
    expect(value[0]).toEqual({ ...example, name: "Zap", id: value[0].id });
    expect(value[0].id).not.toBe(example.id);
    expect(screen.queryByRole("group", { name: "Copy ability from another card" })).toBeNull();
  });

  it("targets cards by tag", () => {
    const SPELL = snap.cardTypes.find((t) => t.name === "Spell")!.id;
    const a: Ability = {
      id: "t",
      trigger: { event: "ongoing", zone: "field" },
      targets: [{ key: "spirits", kind: "card", filter: { owner: "self", cardTypeId: SPELL, tag: "Spirit" }, chooser: "all" }],
      steps: [{ do: "effect", effect: "cardforge.modify-value", target: "spirits", params: { field: "attack", amount: 5 } }],
    };
    expect(describeAbility(a, ctx)).toBe("While this card is in the Field: give each Spirit Spell you control +5 Attack.");
  });
});

describe("condition editor", () => {
  it("runs custom conditions through a condition effect with generated settings", async () => {
    const user = userEvent.setup();
    let value: Condition = { type: "custom", description: "Even turns", effectId: null };
    function C() {
      const [v, setV] = useState<Condition>(value);
      return (
        <ConditionEditor
          value={v}
          snap={snap}
          onChange={(n) => {
            setV(n);
            value = n;
          }}
        />
      );
    }
    render(<C />);
    const picker = await screen.findByLabelText("Checked by");
    await screen.findByRole("option", { name: "Even turns" });
    await user.selectOptions(picker, "pixxel.even-turn");
    await user.type(screen.getByLabelText("Offset (optional)"), "1");
    expect(value).toEqual({ type: "custom", description: "Even turns", effectId: "pixxel.even-turn", params: { offset: 1 } });
  });
});

describe("optional costs, choose one and go to phase", () => {
  it("describes them in plain language", () => {
    const a: Ability = {
      id: "m",
      trigger: { event: "played", source: { who: "this" } },
      steps: [
        { do: "may", key: "may1", cost: { resources: { [ENERGY]: 2 } }, steps: [{ do: "effect", effect: "cardforge.draw", params: { count: 1 } }], else: [{ do: "effect", effect: "cardforge.go-to-phase", params: {} }] },
        {
          do: "chooseOne",
          key: "choice1",
          options: [
            { label: "Draw", steps: [{ do: "effect", effect: "cardforge.draw", params: { count: 2 } }] },
            { label: "Skip", steps: [] },
          ],
        },
      ],
    };
    expect(describeAbility(a, ctx)).toBe(
      'When this card is played: you may pay 2 Energy; if you do, you draw 1 card; if you don\'t, end the turn, then choose one — "Draw": you draw 2 cards; or "Skip": do nothing.',
    );
  });

  it("adds a you-may step with a cost and a choose-one step with options", async () => {
    const user = userEvent.setup();
    let value: Ability[] = [];
    const start: Ability = { id: "c", trigger: { event: "played", source: { who: "this" } }, steps: [{ do: "effect", effect: "cardforge.draw", params: {} }] };
    render(<Harness initial={[start]} onValue={(v) => (value = v)} />);
    await user.click(screen.getByRole("button", { name: /Ability 1/ }));
    const doBlock = screen.getByRole("group", { name: "Do" });
    await user.selectOptions(within(doBlock).getAllByLabelText("Step")[0], "may");
    expect(value[0].steps[0]).toEqual({ do: "may", key: "may1", steps: [] });
    await user.type(within(doBlock).getByLabelText("Energy"), "2");
    expect(value[0].steps[0]).toMatchObject({ do: "may", cost: { resources: { [ENERGY]: 2 } } });
    // A second top-level step becomes "choose one"; its key differs.
    await user.click(within(doBlock).getAllByRole("button", { name: "Add step" }).at(-1)!);
    const kinds = within(doBlock).getAllByLabelText("Step");
    await user.selectOptions(kinds[kinds.length - 1], "chooseOne");
    expect(value[0].steps[1]).toMatchObject({ do: "chooseOne", key: "choice1" });
    await user.click(within(doBlock).getByRole("button", { name: "Add option" }));
    await user.clear(within(doBlock).getByLabelText("Option 3 label"));
    await user.type(within(doBlock).getByLabelText("Option 3 label"), "Rest");
    const step = value[0].steps[1];
    expect(step.do === "chooseOne" && step.options.map((o) => o.label)).toEqual(["Option 1", "Option 2", "Rest"]);
    expect(screen.queryByRole("list", { name: "Ability problems" })).toHaveTextContent("needs at least one step");
  });

  it("offers decisions inside if as questions asked while it resolves", async () => {
    const user = userEvent.setup();
    const start: Ability = { id: "i", trigger: { event: "played", source: { who: "this" } }, steps: [{ do: "if", condition: { type: "turnOf", owner: "self" }, then: [{ do: "effect", effect: "cardforge.draw", params: {} }] }] };
    render(<Harness initial={[start]} onValue={() => {}} />);
    await user.click(screen.getByRole("button", { name: /Ability 1/ }));
    const [outer, inner] = within(screen.getByRole("group", { name: "Do" })).getAllByLabelText("Step");
    expect(within(outer).getByRole("option", { name: "You may… (optional, can have a cost)" })).toBeInTheDocument();
    expect(within(inner).getByRole("option", { name: "You may… (asked while it resolves)" })).toBeInTheDocument();
  });
});

describe("coin flips, tapped and face-down cards", () => {
  it("describes them in plain language", () => {
    const a: Ability = {
      id: "f",
      trigger: { event: "activated" },
      cost: { tap: true },
      targets: [{ key: "t", kind: "card", filter: { owner: "opponent", tapped: true, faceDown: false }, chooser: "all" }],
      steps: [
        { do: "coinFlip", heads: [{ do: "effect", effect: "cardforge.turn-face", params: { side: "down" }, target: "t" }], tails: [{ do: "effect", effect: "cardforge.tap", params: { mode: "untap" } }] },
        { do: "if", condition: { type: "cardState", state: "faceDown", value: false }, then: [{ do: "effect", effect: "cardforge.draw", params: {} }] },
      ],
    };
    expect(describeAbility(a, ctx)).toBe(
      "Activate (tap this card): flip a coin: if heads, turn each tapped enemy card that is face up face down; if tails, untap this card, then if this card is face up, you draw 1 card.",
    );
    expect(describeAbility({ id: "u", trigger: { event: "turnedFaceUp", source: { who: "this" } }, steps: [{ do: "effect", effect: "cardforge.draw", params: {} }] }, ctx)).toBe(
      "When this card is turned face up: you draw 1 card.",
    );
  });

  it("describes and edits \"this card's element\" and tapping after it resolves", async () => {
    const user = userEvent.setup();
    const land: Ability = {
      id: "l",
      trigger: { event: "activated" },
      cost: { tap: true },
      steps: [{ do: "effect", effect: "cardforge.modify-pool", target: "controller", params: { element: { $element: "this" }, amount: 1 } }],
    };
    expect(describeAbility(land, ctx)).toBe("Activate (tap this card): you gain 1 of this card's element in your pool.");
    expect(describeAbility({ ...land, cost: undefined, tapAfter: true }, ctx)).toBe("Activate: you gain 1 of this card's element in your pool, then tap this card.");
    let value: Ability[] = [];
    render(<Harness initial={[land]} onValue={(v) => (value = v)} />);
    await user.click(screen.getByRole("button", { name: /Ability 1/ }));
    const element = screen.getByLabelText("Element");
    expect(element).toHaveValue("@this");
    await user.selectOptions(element, "Fire");
    expect((value[0].steps[0] as { params: Record<string, unknown> }).params.element).toBe(snap.elements.find((e) => e.name === "Fire")!.id);
    await user.selectOptions(element, "@this");
    expect((value[0].steps[0] as { params: Record<string, unknown> }).params.element).toEqual({ $element: "this" });
    await user.click(screen.getByRole("checkbox", { name: /Then tap this card/ }));
    expect(value[0].tapAfter).toBe(true);
  });

  it("lets a pool effect change the colorless pool", async () => {
    const user = userEvent.setup();
    const crystal: Ability = {
      id: "c",
      trigger: { event: "activated" },
      steps: [{ do: "effect", effect: "cardforge.modify-pool", target: "controller", params: { element: "any", amount: 2 } }],
    };
    expect(describeAbility(crystal, ctx)).toBe("Activate: you gain 2 Colorless in your pool.");
    let value: Ability[] = [];
    render(<Harness initial={[{ ...crystal, steps: [{ do: "effect", effect: "cardforge.modify-pool", target: "controller", params: { element: snap.elements[0].id, amount: 2 } }] }]} onValue={(v) => (value = v)} />);
    await user.click(screen.getByRole("button", { name: /Ability 1/ }));
    const element = screen.getByLabelText("Element");
    expect(within(element).queryByRole("option", { name: "Any element" })).toBeNull();
    await user.selectOptions(element, "Colorless (no element)");
    expect((value[0].steps[0] as { params: Record<string, unknown> }).params.element).toBe("any");
  });

  it("offers \"Select element\" with a checkbox per element", async () => {
    const user = userEvent.setup();
    const id = (n: string) => snap.elements.find((e) => e.name === n)!.id;
    const prism: Ability = {
      id: "p",
      trigger: { event: "activated" },
      cost: { tap: true },
      steps: [{ do: "effect", effect: "cardforge.modify-pool", target: "controller", params: { element: id("Fire"), amount: 1 } }],
    };
    let value: Ability[] = [];
    render(<Harness initial={[prism]} onValue={(v) => (value = v)} />);
    await user.click(screen.getByRole("button", { name: /Ability 1/ }));
    const element = () => (value[0].steps[0] as { params: Record<string, unknown> }).params.element;
    await user.selectOptions(screen.getByLabelText("Element"), "Select element (the player picks from a list)");
    expect(element()).toEqual({ $chooseElement: [] });
    const group = screen.getByRole("group", { name: "Element: elements to choose from" });
    expect(within(group).getByText("Tick at least one element.")).toBeInTheDocument();
    // Ticked in any order, kept in the game's element order.
    await user.click(within(group).getByRole("checkbox", { name: "Earth" }));
    await user.click(within(group).getByRole("checkbox", { name: "Fire" }));
    await user.click(within(group).getByRole("checkbox", { name: "Water" }));
    expect(element()).toEqual({ $chooseElement: [id("Fire"), id("Water"), id("Earth")] });
    await user.click(within(group).getByRole("checkbox", { name: "Water" }));
    expect(element()).toEqual({ $chooseElement: [id("Fire"), id("Earth")] });
    expect(describeAbility(value[0], ctx)).toBe("Activate (tap this card): you gain 1 Fire or Earth (your pick) in your pool.");
    const three = { ...prism, steps: [{ ...prism.steps[0], params: { element: { $chooseElement: [id("Fire"), id("Water"), id("Earth")] }, amount: 1 } }] } as Ability;
    expect(describeAbility(three, ctx)).toBe("Activate (tap this card): you gain 1 Fire, Water or Earth (your pick) in your pool.");
  });

  it("adds a coin flip and a tap cost in the editor", async () => {
    const user = userEvent.setup();
    let value: Ability[] = [];
    const start: Ability = { id: "c", trigger: { event: "activated" }, steps: [{ do: "effect", effect: "cardforge.draw", params: {} }] };
    render(<Harness initial={[start]} onValue={(v) => (value = v)} />);
    await user.click(screen.getByRole("button", { name: /Ability 1/ }));
    await user.click(screen.getByRole("checkbox", { name: "Tap this card (it must be untapped to use this)" }));
    expect(value[0].cost).toEqual({ tap: true });
    await user.selectOptions(within(screen.getByRole("group", { name: "Do" })).getAllByLabelText("Step")[0], "coinFlip");
    expect(value[0].steps[0]).toEqual({ do: "coinFlip", heads: [], tails: [] });
    expect(screen.getByText("Heads")).toBeInTheDocument();
  });
});

describe("only if on target groups", () => {
  const FLYING = snap.keywords.find((k) => k.name === "Flying")!.id;

  it("reads the demo's Flying rule in the preview", () => {
    const attack = (snap.cardTypes.find((t) => t.name === "Unit")!.data as { abilities: Ability[] }).abilities.find((a) => a.name === "Attack a Unit")!;
    expect(describeAbility(attack, ctx)).toContain("one enemy Unit (only if (not (it has Flying) or this card has Flying or this card has Ranged) and (it has Guard or your opponent's Field has exactly 0 Units with Guard))");
  });

  it("adds an only-if condition about the card being chosen", async () => {
    const user = userEvent.setup();
    let value: Ability[] = [];
    render(<Harness initial={[]} onValue={(v) => (value = v)} />);
    await user.click(screen.getByRole("button", { name: "Add ability" }));
    await user.click(screen.getByRole("button", { name: "Add target" }));
    const choose = screen.getByRole("group", { name: "Choose" });
    await user.click(within(choose).getByRole("button", { name: 'Add "only if"' }));
    expect(value[0].targets![0].filter!.condition).toEqual({ type: "hasKeyword", subject: "candidate", keywordId: snap.keywords[0].id });
    // Make it "the card being chosen has Flying" and then "this card has Ranged".
    await user.selectOptions(within(choose).getAllByLabelText("Keyword").at(-1)!, FLYING);
    expect(value[0].targets![0].filter!.condition).toEqual({ type: "hasKeyword", subject: "candidate", keywordId: FLYING });
    const card = within(choose).getAllByLabelText("Card").at(-1)!;
    expect(within(card).getByRole("option", { name: "The card being chosen" })).toBeInTheDocument();
    await user.selectOptions(card, "this");
    expect(value[0].targets![0].filter!.condition).toMatchObject({ type: "hasKeyword", subject: "this" });
    expect(within(choose).getByText("Means: one enemy card (only if this card has Flying).")).toBeInTheDocument();
    // Editing the rest of the filter keeps the condition.
    await user.selectOptions(within(choose).getAllByLabelText("Card type")[0], UNIT);
    expect(value[0].targets![0].filter).toMatchObject({ cardTypeId: UNIT, condition: { subject: "this" } });
  });
});
