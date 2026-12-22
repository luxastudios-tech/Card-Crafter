// "{" suggestions in text inputs, and how a cost component draws amounts.
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it } from "vitest";
import { BraceInput, insertSuggestion, matchSuggestions, openBrace, type BraceSuggestion } from "./components/BraceInput";
import { CardSvg } from "./render/CardSvg";
import { normalizeTemplate } from "./templates/model";
import { textSuggestions } from "./templates/Properties";
import { demoSnapshot } from "./test/demoSnapshot";
import type { Component, CostStyle, SetupSnapshot } from "./api/types";

const SUGGESTIONS: BraceSuggestion[] = [
  { key: "name", hint: "card name" },
  { key: "type", hint: "card type" },
  { key: "attack", hint: "Attack" },
  { key: "Ranged", hint: "keyword" },
];

function Harness({ initial = "" }: { initial?: string }) {
  const [v, setV] = useState(initial);
  return (
    <>
      <BraceInput aria-label="Text" value={v} onValueChange={setV} suggestions={SUGGESTIONS} />
      <output aria-label="Value">{v}</output>
    </>
  );
}

describe("brace suggestions", () => {
  it("finds the brace being typed and replaces it", () => {
    expect(openBrace("ATK {at", 7)).toEqual({ start: 4, query: "at" });
    expect(openBrace("{name} x", 8)).toBeNull();
    expect(matchSuggestions(SUGGESTIONS, "a").map((s) => s.key)).toEqual(["attack", "name", "type", "Ranged"]);
    expect(matchSuggestions(SUGGESTIONS, "ran").map((s) => s.key)).toEqual(["Ranged"]);
    expect(insertSuggestion("ATK {at}", 7, 4, "attack")).toEqual({ text: "ATK {attack}", caret: 12 });
  });

  it("opens on {, filters while typing and inserts with Enter or a click", async () => {
    const user = userEvent.setup();
    render(<Harness />);
    const input = screen.getByLabelText("Text");
    await user.type(input, "Hello {{");
    expect(screen.getAllByRole("option").map((o) => o.textContent)).toEqual(["{name}card name", "{type}card type", "{attack}Attack", "{Ranged}keyword"]);
    await user.type(input, "ty");
    expect(screen.getAllByRole("option")).toHaveLength(1);
    await user.keyboard("{Enter}");
    expect(screen.getByLabelText("Value")).toHaveTextContent("Hello {type}");
    expect(screen.queryByRole("listbox")).toBeNull();

    await user.type(input, " {{");
    await user.keyboard("{ArrowDown}{ArrowDown}");
    expect(screen.getAllByRole("option")[2]).toHaveAttribute("aria-selected", "true");
    await user.click(screen.getByText("{Ranged}"));
    expect(screen.getByLabelText("Value")).toHaveTextContent("Hello {type} {Ranged}");

    await user.type(input, " {{");
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("listbox")).toBeNull();
  });

  it("suggests the bound value, placeholders, fields and keywords once each", () => {
    const fields = [
      { id: "name", label: "Name", kind: "name" as const },
      { id: "attack", label: "Attack", kind: "number" as const },
    ];
    expect(textSuggestions(fields, true, ["Ranged"]).map((s) => s.key)).toEqual(["value", "name", "type", "element", "artist", "attack", "Ranged"]);
    expect(textSuggestions(fields, false, []).map((s) => s.key)).not.toContain("value");
  });
});

describe("cost display", () => {
  const snap: SetupSnapshot = demoSnapshot();
  const fire = snap.elements.find((e) => e.name === "Fire")!;
  const ty = snap.cardTypes[0];
  const s: SetupSnapshot = {
    ...snap,
    elements: snap.elements.map((e) => ({ ...e, data: { ...e.data, iconAssetId: null } })),
    cardTypes: [{ ...ty, data: { ...ty.data, fields: [{ id: "ecost", label: "Cost", kind: "elementCost" }] } }, ...snap.cardTypes.slice(1)],
  };
  const draw = (amount: number, costStyle?: CostStyle) => {
    const template = normalizeTemplate({
      width: 750,
      height: 1050,
      components: [{ id: "c", kind: "cost", field: "ecost", x: 0, y: 0, w: 600, h: 50, costStyle } as Partial<Component> as Component],
    });
    const { container, unmount } = render(<CardSvg template={template} card={{ name: "X", cardTypeId: ty.id, values: { ecost: { [fire.id]: amount } } }} ctx={{ snap: s, assetHref: (id) => id }} />);
    const circles = container.querySelectorAll("circle").length;
    const texts = [...container.querySelectorAll("text")].map((t) => t.textContent);
    unmount();
    return { circles, texts };
  };

  it("repeats the icon, writes the number, or picks automatically", () => {
    expect(draw(3).circles).toBe(3);
    expect(draw(6).circles).toBe(1);
    expect(draw(6, "repeat").circles).toBe(6);
    const n = draw(3, "number");
    expect(n.circles).toBe(1);
    expect(n.texts).toContain("3");
  });
});
