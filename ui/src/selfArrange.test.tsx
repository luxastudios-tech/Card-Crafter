import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import type { Component, TemplateData } from "./api/types";
import { CardSvg } from "./render/CardSvg";
import { overflowing, selfArrange } from "./render/componentLayout";
import { GrowInputs, renameInGrow, suggestGrow } from "./templates/GrowInputs";
import { cloneInto } from "./templates/arrange";
import { baseComponent, emptyTemplate } from "./templates/model";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";

const snap = demoSnapshot();
const card = demoCards()[0];
/** Every letter is half as wide as the text is high. */
const measure = (text: string, size: number) => text.length * size * 0.5;
const box = (id: string, x: number, y: number, w: number, h: number, more: Partial<Component> = {}) => {
  const c = baseComponent({ id, kind: "text", x, y, w, h, ...more });
  return { ...c, padding: 0, font: { ...c.font, size: 20, minSize: 10, lineHeight: 1 } };
};
const doc = (...components: Component[]): TemplateData => ({ ...emptyTemplate(), width: 750, height: 1050, components });
const lines = (n: number) => Array(n).fill("a").join("\n");
const at = (t: TemplateData, id: string) => {
  const c = t.components.find((x) => x.id === id)!;
  return [c.y, c.h];
};

describe("self-arranging layouts", () => {
  it("leaves a template without growing boxes exactly as it is", () => {
    const t = doc(box("a", 0, 0, 100, 20, { text: lines(9) }));
    expect(selfArrange(t, card, snap, measure)).toBe(t);
  });

  it("grows up: the panel stretches, the type line moves and the picture gives up room", () => {
    const t = doc(
      box("art", 50, 100, 650, 500, { kind: "image" }),
      box("type", 50, 610, 650, 30, { kind: "shape" }),
      box("panel", 40, 650, 670, 60, { kind: "shape" }),
      box("rules", 50, 660, 650, 40, {
        text: lines(5),
        grow: { direction: "up", min: 40, max: 300, others: [{ id: "panel", how: "stretch" }, { id: "type", how: "move" }, { id: "art", how: "shrink" }, { id: "gone", how: "move" }] },
      }),
    );
    const out = selfArrange(t, card, snap, measure);
    expect([at(out, "rules"), at(out, "panel"), at(out, "type"), at(out, "art")]).toEqual([
      [600, 100],
      [590, 120],
      [550, 30],
      [100, 440],
    ]);
  });

  it("stops at the highest, and closes a box without text down to the lowest", () => {
    const grow = { direction: "down" as const, min: 0, max: 60, others: [{ id: "b", how: "move" as const }] };
    const long = doc(box("a", 0, 100, 100, 40, { text: lines(9), grow }), box("b", 0, 200, 100, 40));
    expect(at(selfArrange(long, card, snap, measure), "a")).toEqual([100, 60]);
    expect(overflowing(long, card, snap, measure).map((c) => c.id)).toEqual(["a"]);
    const empty = doc(box("a", 0, 100, 100, 40, { grow }), box("b", 0, 200, 100, 40));
    expect(at(selfArrange(empty, card, snap, measure), "b")).toEqual([160, 40]);
  });

  it("adds up boxes above one another, and takes the largest of boxes side by side", () => {
    const grow = { direction: "down" as const, min: 20, max: 500, others: [{ id: "end", how: "move" as const }] };
    const stacked = doc(box("a", 0, 0, 100, 20, { text: lines(2), grow }), box("b", 0, 50, 100, 20, { text: lines(3), grow }), box("end", 0, 100, 300, 20));
    expect(at(selfArrange(stacked, card, snap, measure), "end")[0]).toBe(160);
    const beside = doc(box("a", 0, 0, 100, 20, { text: lines(2), grow }), box("b", 150, 0, 100, 20, { text: lines(3), grow }), box("end", 0, 100, 300, 20));
    expect(at(selfArrange(beside, card, snap, measure), "end")[0]).toBe(140);
  });

  it("is what a card draws, except on the designer's canvas", () => {
    const t = doc(box("a", 0, 0, 100, 20, { text: lines(3), fill: { type: "fixed", color: "#ff0000" }, grow: { direction: "down", min: 20, max: 500 } }));
    const height = (asDesigned: boolean) => {
      const { container, unmount } = render(<CardSvg template={t} card={card} ctx={{ snap, assetHref: String }} measure={measure} asDesigned={asDesigned} />);
      const h = container.querySelector('[data-component="a"] rect')!.getAttribute("height");
      unmount();
      return h;
    };
    expect([height(true), height(false)]).toEqual(["20", "60"]);
  });

  it("suggests what makes room, and keeps the list right when layers are renamed or copied", () => {
    const rules = box("rules", 50, 660, 650, 240);
    const t = doc(box("back", 0, 0, 750, 1050, { kind: "shape" }), box("art", 50, 100, 650, 500, { kind: "image" }), box("type", 50, 610, 650, 30), box("panel", 40, 650, 670, 260, { kind: "shape" }), rules);
    const g = suggestGrow(t, rules);
    expect(g.direction).toBe("up");
    expect(g.others).toEqual([
      { id: "panel", how: "stretch" },
      { id: "type", how: "move" },
      { id: "art", how: "shrink" },
    ]);
    const grown = t.components.map((c) => (c.id === "rules" ? { ...c, grow: g } : c));
    expect(renameInGrow(grown, "type", "kind").find((c) => c.id === "rules")!.grow!.others![1].id).toBe("kind");
    const copies = cloneInto({ ...t, components: grown }, grown.filter((c) => c.id === "rules" || c.id === "panel"), 10);
    expect(copies.find((c) => c.grow)!.grow!.others).toEqual([{ id: copies[0].id, how: "stretch" }]);
  });

  it("is switched on in the properties panel", async () => {
    const onChange = vi.fn();
    const c = box("rules", 50, 660, 650, 240);
    const t = doc(box("art", 50, 100, 650, 500, { kind: "image" }), c);
    const { rerender } = render(<GrowInputs c={c} doc={t} onChange={onChange} />);
    await userEvent.click(screen.getByLabelText("Grow with its text"));
    const grow = onChange.mock.calls[0][0];
    expect(grow.others).toEqual([{ id: "art", how: "shrink" }]);
    rerender(<GrowInputs c={{ ...c, grow }} doc={t} onChange={onChange} />);
    await userEvent.selectOptions(screen.getByLabelText("art makes room"), "");
    expect(onChange).toHaveBeenLastCalledWith({ ...grow, others: [] });
  });
});
