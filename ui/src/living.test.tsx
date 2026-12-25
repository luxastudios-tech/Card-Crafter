// Living cards: which layers are drawn on which side, that only an enlarged
// card moves, and the layer editor.
import { fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { CARD_BACK_KEY, CARD_LIVING_KEY, CARD_VERSIONS_KEY, type Asset, type Card, type Living, type TemplateData } from "./api/types";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";

const client = vi.hoisted(() => ({ api: { assetDataUrl: vi.fn(async (id: string) => `data:${id}`), listAssets: vi.fn(async () => []) } }));
vi.mock("./api/client", async (orig) => ({ ...(await orig<object>()), api: client.api, assetUrl: (id: string) => `asset:${id}` }));

import { LivingArtSection } from "./cards/LivingArtSection";
import { cardDifferences } from "./cards/cardDiff";
import { backSideCard } from "./render/back";
import { CardFace } from "./render/CardFace";
import { cardSvgMarkup } from "./render/exportPng";
import { layLiving, pointerAt } from "./render/living";
import { versionCard } from "./render/versions";
import { ZoomPreview } from "./table/battle";
import { baseComponent, emptyTemplate } from "./templates/model";

const demo = demoSnapshot();
const scout = demoCards().find((c) => c.name === "Ember Scout")!;
const type = demo.cardTypes.find((t) => t.id === scout.cardTypeId)!;
const art = type.data.fields.find((f) => f.kind === "image")!.id;
const data: TemplateData = { ...emptyTemplate(), components: [baseComponent({ id: "pic", kind: "image", imageField: art, x: 50, y: 100, w: 600, h: 400 })] };
const snap = { ...demo, templateVersions: [], templates: [{ ...demo.templates[0], id: "t", data }], templateInfo: [] };
const living: Living = { [art]: { move: -50, layers: [{ assetId: "hero", move: 40 }, { assetId: "sparks", move: 100 }] } };
const card: Card = { ...scout, templateId: "t", values: { ...scout.values, [art]: "sky", [CARD_LIVING_KEY]: living } };
const hrefs = (root: Element) => [...root.querySelectorAll("image")].map((i) => i.getAttribute("href"));

let reduced = false;
beforeEach(() => {
  reduced = false;
  localStorage.clear();
  vi.stubGlobal("matchMedia", (q: string) => ({ matches: reduced && q.includes("reduce"), addEventListener: () => {}, removeEventListener: () => {} }));
});
afterEach(() => vi.unstubAllGlobals());

describe("drawing the layers", () => {
  it("stacks them over the picture, and draws a card without layers as before", () => {
    const { container } = render(<CardFace card={card} snap={snap} />);
    expect(hrefs(container)).toEqual(["asset:sky", "asset:hero", "asset:sparks"]);
    const layers = container.querySelectorAll<SVGGElement>(".living-layer");
    // A layer moves at most 6% of the box's shorter side, and is drawn larger by as much on both sides.
    expect(layers[2].style.getPropertyValue("--living-move")).toBe("24px");
    expect(layers[2].style.getPropertyValue("--living-grow")).toBe("0.12");
    expect(layers[0].style.getPropertyValue("--living-move")).toBe("-12px");
    const plain = render(<CardFace card={{ ...card, values: { ...card.values, [CARD_LIVING_KEY]: undefined } }} snap={snap} live />).container;
    expect(plain.querySelector(".living-layer, .living-card")).toBeNull();
    expect(plain.querySelector("image")?.getAttribute("clip-path")).toBeTruthy();
    // Without its picture there is nothing for the layers to lie on.
    const bare = render(<CardFace card={{ ...card, values: { ...card.values, [art]: undefined } }} snap={snap} live />).container;
    expect(hrefs(bare)).toEqual([]);
  });

  it("puts every layer into a saved image", async () => {
    const svg = await cardSvgMarkup(data, card, snap);
    for (const id of ["sky", "hero", "sparks"]) expect(svg).toContain(`data:${id}`);
    expect(svg).not.toContain("living-card");
  });

  it("moves only an enlarged card, and not for players without animations", () => {
    expect(render(<CardFace card={card} snap={snap} />).container.querySelector(".living-card")).toBeNull();
    const { container, unmount } = render(<CardFace card={card} snap={snap} live />);
    const wrap = container.querySelector<HTMLElement>(".living-card")!;
    wrap.getBoundingClientRect = () => ({ left: 0, top: 0, width: 200, height: 100 }) as DOMRect;
    fireEvent.pointerMove(wrap, { clientX: 150, clientY: 25 });
    expect(wrap.style.getPropertyValue("--living-x")).toBe("0.500");
    expect(wrap.style.getPropertyValue("--living-y")).toBe("-0.500");
    fireEvent.pointerLeave(wrap);
    expect(wrap.style.getPropertyValue("--living-x")).toBe("0.000");
    unmount();
    reduced = true;
    expect(render(<CardFace card={card} snap={snap} live />).container.querySelector(".living-card")).toBeNull();
  });

  it("follows the pointer over the small card an enlarged one belongs to", () => {
    render(<ZoomPreview rect={{ left: 100, top: 100, width: 100, height: 140 }} card={card} snap={snap} size={300} name="Ember Scout" />);
    const wrap = document.querySelector<HTMLElement>(".table-zoom .living-card")!;
    fireEvent.pointerMove(window, { clientX: 100, clientY: 170 });
    expect(wrap.style.getPropertyValue("--living-x")).toBe("-1.000");
    expect(wrap.style.getPropertyValue("--living-y")).toBe("0.000");
    expect(pointerAt({ left: 0, top: 0, width: 0, height: 0 }, 5, 5)).toEqual([0, 0]);
  });
});

describe("other sides", () => {
  it("never puts layers on a picture they were not made for", () => {
    expect(layLiving(living, { [art]: "other" })).toBeUndefined();
    expect(layLiving(living, {})).toEqual(living);
    // Layers of a version that has no picture of its own wait for one.
    const own: Living = { [art]: { move: 0, layers: [{ assetId: "x", move: 1 }] } };
    expect(layLiving(living, { [CARD_LIVING_KEY]: own })).toEqual(living);
    expect(layLiving(living, { [art]: "other", [CARD_LIVING_KEY]: own })).toEqual(own);
  });

  it("draws a version and a back side with the right ones", () => {
    const look = (c: Card) => hrefs(render(<CardFace card={c} snap={snap} />).container);
    expect(look(versionCard(card, { id: "v", name: "V", values: { text: "Hi" } }))).toEqual(["asset:sky", "asset:hero", "asset:sparks"]);
    expect(look(versionCard(card, { id: "v", name: "V", values: { [art]: "night" } }))).toEqual(["asset:night"]);
    const back = (values: Record<string, unknown>, mode: "info" | "face" = "info") => backSideCard({ ...card, values: { ...card.values, [CARD_BACK_KEY]: { mode, templateId: "t", values } } }, snap)!;
    expect(look(back({}))).toEqual(["asset:sky", "asset:hero", "asset:sparks"]);
    expect(look(back({ [art]: "night" }))).toEqual(["asset:night"]);
    expect(look(back({ [art]: "night", [CARD_LIVING_KEY]: { [art]: { move: 0, layers: [{ assetId: "moon", move: 9 }] } } }, "face"))).toEqual(["asset:night", "asset:moon"]);
  });

  it("names the change in a card's history", () => {
    const before = { ...card, values: { ...card.values, [CARD_LIVING_KEY]: undefined, [CARD_VERSIONS_KEY]: undefined } };
    expect(cardDifferences(before, card, demo)).toEqual([{ label: "Living artwork", from: "", to: "Set" }]);
  });
});

describe("the layer editor", () => {
  const asset = (id: string) => ({ id, kind: "artwork", mime: "image/png", originalFilename: `${id}.png` }) as Asset;
  function Editor({ start }: { start: Record<string, unknown> }) {
    const [values, setValues] = useState(start);
    return (
      <>
        <LivingArtSection fields={type.data.fields} values={values} assets={["sky", "hero", "sparks", "fog"].map(asset)} disabled={false} onChange={setValues} />
        <output>{JSON.stringify(values[CARD_LIVING_KEY] ?? null)}</output>
      </>
    );
  }
  const now = () => JSON.parse(document.querySelector("output")!.textContent!) as Living | null;

  it("adds, moves, reorders and removes layers, at most three", async () => {
    const user = userEvent.setup();
    render(<Editor start={{ [art]: "sky" }} />);
    await user.click(screen.getByRole("button", { name: "Add living artwork" }));
    const add = () => screen.queryByLabelText(/^Add a layer to/);
    await user.selectOptions(add()!, "hero");
    await user.selectOptions(add()!, "sparks");
    expect(now()![art].layers.map((l) => l.assetId)).toEqual(["hero", "sparks"]);
    expect(now()![art].layers[1].move).toBeGreaterThan(now()![art].layers[0].move);
    await user.selectOptions(add()!, "fog");
    expect(add()).toBeNull();
    const group = screen.getByRole("group", { name: /^Layers of/ });
    fireEvent.change(within(group).getAllByRole("slider")[0], { target: { value: "-80" } });
    expect(now()![art].move).toBe(-80);
    await user.click(within(group).getByRole("button", { name: /layer 3 backward/ }));
    expect(now()![art].layers.map((l) => l.assetId)).toEqual(["hero", "fog", "sparks"]);
    for (let i = 0; i < 3; i++) await user.click(within(group).getByRole("button", { name: /^Remove .*layer 1/ }));
    expect(now()).toBeNull();
  });

  it("stays away while there is no picture", () => {
    const { container } = render(<Editor start={{}} />);
    expect(container.querySelector("fieldset, button")).toBeNull();
  });
});
