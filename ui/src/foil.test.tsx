import { render } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { FoilKind, TemplateData } from "./api/types";
import { CardSvg } from "./render/CardSvg";
import { artWindows } from "./render/foil";
import { demoSnapshot } from "./test/demoSnapshot";
import { baseComponent, emptyTemplate, sampleCard } from "./templates/model";

const snap = demoSnapshot();
const unit = snap.cardTypes.find((t) => t.name === "Unit");
const ctx = { snap, assetHref: (id: string) => `asset://${id}` };

function template(): TemplateData {
  const t = emptyTemplate();
  const art = baseComponent({ id: "art", kind: "image", x: 20, y: 40, w: 200, h: 150, imageField: "artwork" });
  return { ...t, components: [art] };
}

const foil = (area: FoilKind["area"], extra: Partial<FoilKind["look"]> = {}): FoilKind => ({
  id: `f-${area}`,
  name: area,
  area,
  weight: 1,
  look: { pattern: "holo", colors: ["#ff0000", "#0000ff"], intensity: 0.5, angle: 30, speed: 0, ...extra },
});

describe("foil shine on cards", () => {
  it("draws nothing without a foil", () => {
    const { container } = render(<CardSvg template={template()} card={sampleCard(snap, unit)} ctx={ctx} />);
    expect(container.querySelector("[data-foil]")).toBeNull();
  });

  it("clips an art foil to the picture, masks the picture out of a frame foil, and covers the card with a full foil", () => {
    const t = template();
    expect(artWindows(t).map((c) => c.id)).toEqual(["art"]);
    const art = render(<CardSvg template={t} card={sampleCard(snap, unit)} ctx={ctx} foil={foil("art")} />).container;
    const g = art.querySelector('[data-foil="f-art"]')!;
    expect(g.getAttribute("clip-path")).toMatch(/^url\(#foil-clip-/);
    expect(g.querySelector("clipPath rect")!.getAttribute("width")).toBe("200");

    const frame = render(<CardSvg template={t} card={sampleCard(snap, unit)} ctx={ctx} foil={foil("frame")} />).container;
    const f = frame.querySelector('[data-foil="f-frame"]')!;
    expect(f.getAttribute("mask")).toMatch(/^url\(#foil-mask-/);
    expect(f.querySelectorAll("mask rect")).toHaveLength(2);

    const full = render(<CardSvg template={t} card={sampleCard(snap, unit)} ctx={ctx} foil={foil("full")} />).container;
    const u = full.querySelector('[data-foil="f-full"]')!;
    expect(u.getAttribute("clip-path")).toBeNull();
    expect(u.getAttribute("mask")).toBeNull();
  });

  it("moves only when it has a speed, and tiles a texture when one is chosen", () => {
    const t = template();
    const still = render(<CardSvg template={t} card={sampleCard(snap, unit)} ctx={ctx} foil={foil("full")} />).container;
    expect(still.querySelector("animateTransform")).toBeNull();
    const moving = render(<CardSvg template={t} card={sampleCard(snap, unit)} ctx={ctx} foil={foil("full", { speed: 3, textureAssetId: "tex1" })} />).container;
    expect(moving.querySelector("animateTransform")!.getAttribute("dur")).toBe("3s");
    // One whole gradient along its own direction, at any angle.
    const grad = moving.querySelector("linearGradient")!;
    const at = (k: string) => Number(grad.getAttribute(k));
    const [tx, ty] = moving.querySelector("animateTransform")!.getAttribute("to")!.split(" ").map(Number);
    expect(tx).toBeCloseTo(at("x2") - at("x1"));
    expect(ty).toBeCloseTo(at("y2") - at("y1"));
    expect(Math.hypot(tx, ty)).toBeCloseTo(1, 1);
    expect(moving.querySelector('pattern image')!.getAttribute("href")).toBe("asset://tex1");
  });
});
