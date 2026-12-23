import { describe, expect, it } from "vitest";
import { editedName, picturePlaces, windowShapes } from "./components/ArtworkEditor";
import { adjustColors, coverScale, cropToRatio, dragCrop, edgeColor, NO_EDITS, readEdits, removeBackground, type Pixels } from "./render/touchUp";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";

/** A picture from letters: w white, r red, . see-through, p pink (half red on white). */
function picture(...rows: string[]): Pixels {
  const colors: Record<string, number[]> = { w: [250, 250, 250, 255], r: [200, 0, 0, 255], ".": [0, 0, 0, 0], p: [240, 190, 190, 255] };
  return { width: rows[0].length, height: rows.length, data: new Uint8ClampedArray(rows.flatMap((r) => [...r].flatMap((c) => colors[c]))) };
}
const alpha = (p: Pixels) => Array.from({ length: p.height }, (_, y) => Array.from({ length: p.width }, (_, x) => p.data[(y * p.width + x) * 4 + 3]));

describe("taking out a background", () => {
  const ring = () => picture("wwwwwww", "wrrrrrw", "wrwwwrw", "wrwwwrw", "wrrrrrw", "wwwwwww");

  it("finds the color of the edges", () => {
    expect(edgeColor(ring())).toBe("#fafafa");
    expect(edgeColor(picture("...", ".r.", "..."))).toBeNull();
  });

  it("clears only what touches the edges, unless asked for the inside too", () => {
    const outer = ring();
    removeBackground(outer, { color: null, tolerance: 10, inside: false });
    expect(alpha(outer)[0].every((a) => a === 0)).toBe(true);
    expect(alpha(outer)[2]).toEqual([0, 255, 255, 255, 255, 255, 0]);
    const all = ring();
    removeBackground(all, { color: null, tolerance: 10, inside: true });
    expect(alpha(all)[2]).toEqual([0, 255, 0, 0, 0, 255, 0]);
  });

  it("softens edges and takes the background's color out of them", () => {
    const p = picture("wwwww", "wpppw", "wprpw", "wpppw", "wwwww");
    removeBackground(p, { color: null, tolerance: 10, inside: false });
    const a = alpha(p)[1][1];
    expect(a).toBeGreaterThan(50);
    expect(a).toBeLessThan(200);
    const i = (p.width + 1) * 4;
    expect(p.data[i + 1]).toBeLessThan(190);
    expect(alpha(p)[2][2]).toBe(255);
  });
});

describe("colors and shapes", () => {
  it("brightens the middle and keeps black and white", () => {
    const p: Pixels = { width: 3, height: 1, data: new Uint8ClampedArray([0, 0, 0, 255, 100, 100, 100, 255, 255, 255, 255, 255]) };
    adjustColors(p, { brightness: 50, contrast: 0, saturation: 0 });
    expect([p.data[0], p.data[8]]).toEqual([0, 255]);
    expect(p.data[4]).toBeGreaterThan(130);
    const c: Pixels = { width: 1, height: 1, data: new Uint8ClampedArray([200, 100, 50, 255]) };
    adjustColors(c, { brightness: 0, contrast: 0, saturation: -100 });
    expect(c.data[0]).toBe(c.data[1]);
  });

  it("keeps the crop inside the picture and in shape", () => {
    const start = { x: 0.2, y: 0.2, w: 0.5, h: 0.5 };
    expect(dragCrop(start, "move", 1, -1, null)).toEqual({ x: 0.5, y: 0, w: 0.5, h: 0.5 });
    const se = dragCrop(start, "se", 1, 0.1, 1);
    expect(se.w).toBeCloseTo(se.h);
    expect(se.x + se.w).toBeLessThanOrEqual(1);
    const nw = dragCrop(start, "nw", -1, -1, 2);
    expect(nw.w / nw.h).toBeCloseTo(2);
    expect(nw.x + nw.w).toBeCloseTo(0.7);
    expect(nw.x).toBeGreaterThanOrEqual(-1e-9);
    expect(dragCrop(start, "e", -5, 0, null).w).toBeCloseTo(0.03);
    expect(cropToRatio(start, 0.5)).toEqual({ x: 0.2, y: 0, w: 0.5, h: 1 });
    expect(coverScale(100, 100, 0)).toBe(1);
    expect(coverScale(100, 100, 45)).toBeCloseTo(Math.SQRT2);
  });

  it("reads stored edits, putting nonsense back to no change", () => {
    expect(readEdits(undefined)).toEqual(NO_EDITS);
    expect(readEdits({ turns: 9, crop: { x: 0.5, w: 5 }, brightness: "x", background: { color: "red", tolerance: 500 } })).toEqual({
      ...NO_EDITS,
      turns: 3,
      crop: { x: 0.5, y: 0, w: 0.5, h: 1 },
      background: { color: null, tolerance: 100, inside: false },
    });
  });
});

describe("saving a touched-up picture", () => {
  it("names it after the original", () => {
    expect(editedName("hero.png", ["hero.png"], "png")).toBe("hero (edited).png");
    expect(editedName("hero (edited).png", ["hero.png", "Hero (edited).jpg"], "jpg")).toBe("hero (edited 2).jpg");
  });

  it("finds the cards showing a picture, and the templates' picture windows", () => {
    const card = { ...demoCards()[0], values: { art: "a1", other: "a2", $back: { name: "B", values: { art: "a1" } } } };
    expect(picturePlaces([card, { ...card, id: "gone", deletedAt: "x" }], "a1")).toEqual([
      { cardId: card.id, field: "art", back: false },
      { cardId: card.id, field: "art", back: true },
    ]);
    expect(windowShapes(demoSnapshot()).length).toBeGreaterThan(0);
  });
});
