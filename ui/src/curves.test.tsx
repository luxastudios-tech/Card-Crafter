import { render } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { Component } from "./api/types";
import { CardSvg } from "./render/CardSvg";
import { arcOf, layoutInBox } from "./render/componentLayout";
import { arcPath } from "./render/curvedText";
import { baseComponent, emptyTemplate } from "./templates/model";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";

const snap = demoSnapshot();
const card = demoCards()[0];
const measure = (text: string, size: number) => text.length * size * 0.5;
const draw = (...components: Component[]) => render(<CardSvg template={{ ...emptyTemplate(), components }} card={card} ctx={{ snap, assetHref: String }} measure={measure} />).container;
const title = (curve?: number, more: Partial<Component> = {}) => {
  const c = baseComponent({ id: "t", kind: "text", text: "Hello", x: 100, y: 100, w: 400, h: 100, ...more });
  return { ...c, padding: 0, font: { ...c.font, size: 40, curve } };
};
const ends = (d: string) => {
  const [x1, y1, r, , , , sweep, x2, y2] = d.replace(/[MA]/g, "").trim().split(/\s+/).map(Number);
  return { x1, y1, r, sweep, x2, y2 };
};

describe("curved text", () => {
  it("spans the box, up or down in the middle", () => {
    const arc = arcOf(title(180))!;
    expect(arc.radius).toBeCloseTo(200);
    expect(arc.length).toBeCloseTo(Math.PI * 200);
    expect(arcOf(title())).toBeNull();
    const up = ends(arcPath(arc, 300, 150, 0));
    expect([up.x1, up.x2, up.y1, up.sweep]).toEqual([100, 500, 350, 1]);
    const down = ends(arcPath(arcOf(title(-180))!, 300, 150, 0));
    expect([down.x1, down.x2, down.y1, down.sweep]).toEqual([100, 500, 150, 0]);
  });

  it("keeps lines apart along the same circle", () => {
    const arc = arcOf(title(90))!;
    const [a, b] = [ends(arcPath(arc, 300, 150, 0)), ends(arcPath(arc, 300, 150, 40))];
    expect(a.r - b.r).toBeCloseTo(40, 1);
  });

  it("draws along a path only when bent, with the room of the arc's length", () => {
    const flat = draw(title());
    expect(flat.querySelector("textPath")).toBeNull();
    const bent = draw(title(60));
    const path = bent.querySelector("textPath")!;
    expect(path.textContent).toBe("Hello");
    expect(bent.querySelector(path.getAttribute("href")!)).not.toBeNull();
    const wide = title(180, { text: "x".repeat(28) });
    expect(layoutInBox(wide, "x".repeat(28), card, snap, measure, false).lines).toHaveLength(1);
  });
});

describe("soft edges and blending", () => {
  it("masks a picture with soft edges and leaves others clipped", () => {
    const pic = (softEdge?: number) => baseComponent({ id: "p", kind: "image", imageAssetId: "a", x: 0, y: 0, w: 200, h: 100, softEdge });
    const plain = draw(pic()).querySelector("image")!;
    expect([!!plain.getAttribute("clip-path"), plain.getAttribute("mask")]).toEqual([true, null]);
    const soft = draw(pic(500));
    expect(soft.querySelector("image")!.getAttribute("mask")).toMatch(/-soft\)/);
    // Never more than 40% of the shorter side.
    expect(soft.querySelector("mask rect")!.getAttribute("height")).toBe("20");
  });

  it("blends with the layers below", () => {
    const el = draw(baseComponent({ id: "s", kind: "shape", fill: { type: "fixed", color: "#ff0000" }, blend: "multiply" })).querySelector<SVGGElement>('[data-component="s"]')!;
    expect(el.getAttribute("style")).toContain("multiply");
  });
});
