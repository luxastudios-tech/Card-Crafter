import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it } from "vitest";
import type { Ability, FieldDef, KeywordData } from "./api/types";
import { FieldInput } from "./cards/FieldInput";
import { describeAbility } from "./effects/describe";
import { costEntries, fieldText, inlineIcon } from "./render/resolve";
import { KeywordEditor } from "./setup/editors";
import { asksForX, clampX } from "./table/xValue";
import { demoSnapshot } from "./test/demoSnapshot";
import { effectLibrary } from "./test/effectLibrary";

const snap = demoSnapshot();
const unit = snap.cardTypes.find((t) => t.name === "Unit")!;
const fire = snap.elements.find((e) => e.name === "Fire")!.id;
const earth = snap.elements.find((e) => e.name === "Earth")!.id;
const ctx = { snap, library: effectLibrary };

function Field({ field, initial, seen }: { field: FieldDef; initial?: unknown; seen: (v: unknown) => void }) {
  const [v, setV] = useState<unknown>(initial);
  return (
    <FieldInput
      field={field}
      value={v}
      snap={snap}
      assets={[]}
      onChange={(n) => {
        setV(n);
        seen(n);
      }}
    />
  );
}

describe("X values", () => {
  it("lets a number field and an element cost be X", async () => {
    const user = userEvent.setup();
    let last: unknown;
    const attack = unit.data.fields.find((f) => f.id === "attack")!;
    render(<Field field={attack} initial={2} seen={(v) => (last = v)} />);
    await user.click(screen.getByRole("button", { name: "Attack: use X" }));
    expect(last).toBe("X");
    expect(screen.getByRole("img", { name: "Attack is X" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Attack: use X" }));
    expect(last).toBeUndefined();
  });

  it("sets X in an element cost and draws it as a circled X", async () => {
    const user = userEvent.setup();
    let last: unknown;
    const cost = unit.data.fields.find((f) => f.id === "cost")!;
    render(<Field field={cost} initial={{ any: 1 }} seen={(v) => (last = v)} />);
    await user.click(screen.getByRole("button", { name: "Cost Fire: use X" }));
    expect(last).toEqual({ any: 1, [fire]: "X" });
    const card = { cardTypeId: unit.id, name: "Blaze", values: { cost: { [fire]: "X" }, attack: "X" } };
    expect(costEntries(card, "cost", snap)).toEqual([expect.objectContaining({ key: fire, amount: "X" })]);
    expect(fieldText(card, "attack", snap)).toBe("Ⓧ");
    expect(inlineIcon("X", snap)).toEqual(expect.objectContaining({ label: "X", assetId: null }));
  });

  it("edits how X is worked out", async () => {
    const user = userEvent.setup();
    let last: unknown;
    const field: FieldDef = { id: "xv", label: "X", kind: "xValue" };
    render(<Field field={field} seen={(v) => (last = v)} />);
    await user.selectOptions(screen.getByLabelText("X: where X comes from"), "count");
    expect(last).toEqual({ source: "count" });
    await user.selectOptions(screen.getByLabelText("Element"), earth);
    expect(last).toEqual({ source: "count", filter: { elementId: earth } });
  });

  it("knows which cards ask for X when played", () => {
    expect(asksForX({ attack: "X" }, unit.data)).toBe(true);
    expect(asksForX({ attack: 2 }, unit.data)).toBe(false);
    expect(clampX(12, { min: 0, max: 5 })).toBe(5);
  });

  it("describes X, counted amounts and cost changes for the next card", () => {
    const a: Ability = {
      id: "a",
      trigger: { event: "played", source: { who: "this" } },
      steps: [
        { do: "effect", effect: "cardforge.damage", params: { amount: { $x: "ability" }, field: "health" }, target: "this" },
        { do: "effect", effect: "cardforge.modify-cost", params: { amount: 2, element: earth, mode: "reduce" }, target: "controller" },
        { do: "effect", effect: "cardforge.modify-cost", params: { amount: { $count: { owner: "self", tag: "Pirate" } }, element: "all" }, target: "this" },
      ],
    };
    expect(describeAbility(a, ctx)).toBe(
      "When this card is played: deal X damage to this card, then the next card you play costs 2 Earth less, then this card costs the number of Pirate cards you control of every element less.",
    );
  });
});

describe("deck copies keyword", () => {
  it("sets how many copies a keyword allows", async () => {
    const user = userEvent.setup();
    let last: KeywordData | null = null;
    function K() {
      const [d, setD] = useState<KeywordData>({ description: "", reminderText: "", kind: "passive", behavior: null, parameters: [{ key: "copies", label: "Copies", kind: "number", default: 20 }] });
      return (
        <KeywordEditor
          data={d}
          snap={snap}
          assets={[]}
          selfId={null}
          onChange={(n) => {
            setD(n);
            last = n;
          }}
        />
      );
    }
    render(<K />);
    await user.selectOptions(screen.getByLabelText("Copies in a deck"), "any");
    expect(last!.deckCopies).toEqual({});
    await user.selectOptions(screen.getByLabelText("Copies in a deck"), "param");
    expect(last!.deckCopies).toEqual({ param: "copies" });
    await user.selectOptions(screen.getByLabelText("Copies in a deck"), "fixed");
    expect(last!.deckCopies).toEqual({ copies: 20 });
  });
});
