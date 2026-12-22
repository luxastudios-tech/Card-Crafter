import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Asset, Card, SetupSnapshot, TemplateData } from "./api/types";

const looks = vi.hoisted(() => ({
  setAssetCredit: vi.fn(),
  listFrames: vi.fn(),
  printedSlips: vi.fn(),
  markSlipsPrinted: vi.fn(),
  writeExport: vi.fn(),
}));
vi.mock("./api/looks", () => ({ looksApi: looks }));
const client = vi.hoisted(() => ({ api: { effectLibrary: vi.fn(async () => []), listAssets: vi.fn(async () => [] as unknown[]) } }));
vi.mock("./api/client", async (orig) => ({ ...(await orig<object>()), api: client.api, assetUrl: (id: string) => `asset:${id}` }));

import { CreditsDialog } from "./components/CreditsDialog";
import { PrintSheetDialog } from "./components/PrintSheetDialog";
import { TabletopSimDialog } from "./components/TabletopSimDialog";
import { CreditsView, creditEntries } from "./frontend/CreditsView";
import { CardSvg } from "./render/CardSvg";
import { overflowing } from "./render/componentLayout";
import { componentText, isVisible } from "./render/resolve";
import { fingerprint, slipFor, slipMark, slipSvg } from "./render/slips";
import { placeSymbols } from "./render/symbols";
import { bestGrid, fileUrl, planSheets, savedObject, ttsCards, MAX_SIDE } from "./render/tabletopSim";
import { fitFrame, frameFields, matchFields } from "./templates/frames";
import { baseComponent, emptyTemplate, fieldOptions, fixed, newComponent } from "./templates/model";
import { worstCaseCard } from "./templates/worstCase";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";

const snap = demoSnapshot();
const cards = demoCards();
const byId = new Map(cards.map((c) => [c.id, c]));
const named = (n: string) => cards.find((c) => c.name === n)!;
const ember = named("Ember Scout");
const typeOf = (c: Card) => snap.cardTypes.find((t) => t.id === c.cardTypeId)!;
const numberField = typeOf(ember).data.fields.find((f) => f.kind === "number")!.id;
const imageField = typeOf(ember).data.fields.find((f) => f.kind === "image")!.id;
const doc = (...components: TemplateData["components"]): TemplateData => ({ ...emptyTemplate(), components });

describe("artist credits", () => {
  const withArt: Card = { ...ember, values: { ...ember.values, [imageField]: "pic1" } };
  const credited: SetupSnapshot = { ...snap, artists: { pic1: "Ana Reyes" } };

  it("prints the artist of the card's picture, and nothing without one", () => {
    const line = baseComponent({ id: "a", kind: "text", text: "[Art: {artist}]", showWhen: [{ field: "artist", op: "notEmpty" }] });
    expect(componentText(line, withArt, credited)).toBe("Art: Ana Reyes");
    expect(isVisible(line, withArt, credited)).toBe(true);
    expect(componentText(line, ember, credited)).toBe("");
    expect(isVisible(line, ember, credited)).toBe(false);
    expect(componentText(baseComponent({ id: "b", kind: "text", field: "artist" }), withArt, credited)).toBe("Ana Reyes");
    expect(componentText(baseComponent({ id: "b", kind: "text", field: "artist" }), withArt, snap)).toBe("");
  });

  it("offers the artist as a field once, and leaves a field of that name to the creator", () => {
    expect(fieldOptions(snap, null).filter((f) => f.id === "artist")).toEqual([{ id: "artist", label: "Artist of the picture", kind: "artist" }]);
    const own = structuredClone(credited);
    const ty = own.cardTypes.find((t) => t.id === ember.cardTypeId)!;
    ty.data.fields.push({ ...ty.data.fields.find((f) => f.kind === "number")!, id: "artist", label: "My artist", kind: "text" });
    expect(fieldOptions(own, null).filter((f) => f.id === "artist")[0].label).toBe("My artist");
    expect(componentText(baseComponent({ id: "b", kind: "text", field: "artist" }), { ...withArt, values: { ...withArt.values, artist: "Typed" } }, own)).toBe("Typed");
  });

  const asset = (id: string, over: Partial<Asset> = {}): Asset => ({ id, kind: "artwork", relativePath: `assets/artwork/${id}.png`, originalFilename: `${id}.png`, sha256: "", sizeBytes: 1, mime: "image/png", importedAt: "", ...over });

  it("groups the credits page by artist, with the cards they drew", () => {
    const list = creditEntries(
      [
        asset("pic1", { credit: { artist: "Ana Reyes", license: "CC BY 4.0" } }),
        asset("pic2", { credit: { artist: "ana reyes" } }),
        asset("tune", { mime: "audio/ogg", credit: { source: "freesound.org" } }),
        asset("none"),
      ],
      [withArt],
      snap,
    );
    expect(list).toEqual([
      { artist: "Ana Reyes", cards: ["Ember Scout"], others: ["1 picture"], sources: [], licenses: ["CC BY 4.0"] },
      { artist: "", cards: [], others: ["1 sound"], sources: ["freesound.org"], licenses: [] },
    ]);
  });

  it("shows the credits page, and says so when there are none", async () => {
    client.api.listAssets.mockResolvedValueOnce([asset("pic1", { credit: { artist: "Ana Reyes", license: "CC0" } })]);
    const { unmount } = render(<CreditsView snap={snap} cards={new Map([[withArt.id, withArt]])} />);
    expect(await screen.findByRole("heading", { name: "Ana Reyes" })).toBeInTheDocument();
    expect(screen.getByText("Ember Scout")).toBeInTheDocument();
    expect(screen.getByText("License: CC0")).toBeInTheDocument();
    unmount();
    render(<CreditsView snap={snap} cards={new Map()} />);
    expect(await screen.findByText("This game has no credits.")).toBeInTheDocument();
  });

  it("credits several files at once and keeps what was not typed", async () => {
    const user = userEvent.setup();
    looks.setAssetCredit.mockResolvedValue(1);
    const changed = vi.fn(async () => {});
    render(<CreditsDialog assets={[asset("one", { credit: { artist: "Old", source: "web" } }), asset("two"), asset("three")]} readOnly={false} onClose={vi.fn()} onChanged={changed} />);
    await user.click(screen.getByRole("checkbox", { name: /one\.png/ }));
    await user.click(screen.getByRole("checkbox", { name: /two\.png/ }));
    expect(screen.getByLabelText("Source")).toHaveAttribute("placeholder", expect.stringContaining("Different"));
    await user.type(screen.getByLabelText("Artist"), "Ben");
    await user.click(screen.getByRole("button", { name: "Save credit" }));
    await waitFor(() => expect(changed).toHaveBeenCalled());
    expect(looks.setAssetCredit.mock.calls).toEqual([
      [["one"], { artist: "Ben", source: "web" }],
      [["two"], { artist: "Ben" }],
    ]);
  });
});

describe("repeating symbols", () => {
  const stars = (over = {}) => baseComponent({ id: "s", kind: "symbols", field: numberField, shape: "star", fill: fixed("#ffcc00"), w: 200, h: 40, ...over });
  const card = (n: unknown) => ({ ...ember, values: { ...ember.values, [numberField]: n } });
  const count = (c: ReturnType<typeof stars>, n: unknown) => {
    const { container } = render(<CardSvg template={doc(c)} card={card(n)} ctx={{ snap, assetHref: (id) => `x:${id}` }} />);
    return container.querySelector('[data-component="s"]')!;
  };

  it("draws one symbol per point, none for zero", () => {
    expect(count(stars(), 4).querySelectorAll('[fill="#ffcc00"]')).toHaveLength(4);
    expect(count(stars(), 0).querySelectorAll('[fill="#ffcc00"]')).toHaveLength(0);
    expect(count(stars(), undefined).querySelectorAll('[fill="#ffcc00"]')).toHaveLength(0);
  });

  it("shows the ones not reached, and one symbol with the number above the most", () => {
    const five = stars({ symbols: { max: 5, gap: 0.1, empty: fixed("#dddddd") } });
    const three = count(five, 3);
    expect(three.querySelectorAll('[fill="#ffcc00"]')).toHaveLength(3);
    expect(three.querySelectorAll('[fill="#dddddd"]')).toHaveLength(2);
    const many = count(five, 12);
    expect(many.querySelectorAll('[fill="#ffcc00"]')).toHaveLength(1);
    expect(many).toHaveTextContent("12");
    expect(count(five, "X")).toHaveTextContent("X");
  });

  it("repeats an uploaded icon in the fill color", () => {
    const g = count(stars({ shape: "custom", shapeAssetId: "ico" }), 2);
    expect(g.querySelectorAll('mask image[href="x:ico"]')).toHaveLength(2);
  });

  it("stays inside the box, stacks in a tall one and follows the alignment", () => {
    const font = { align: "end" as const };
    const row = placeSymbols({ x: 10, y: 5, w: 100, h: 40, font }, 6, 0.2);
    expect(row[0].x).toBeCloseTo(10);
    expect(row[5].x + row[5].d).toBeCloseTo(110);
    const two = placeSymbols({ x: 10, y: 5, w: 100, h: 40, font }, 2, 0);
    expect(two.map((p) => p.x)).toEqual([30, 70]);
    const tall = placeSymbols({ x: 0, y: 0, w: 20, h: 100, font: { align: "start" } }, 3, 0);
    expect(tall.map((p) => [p.x, p.y])).toEqual([
      [0, 0],
      [0, 20],
      [0, 40],
    ]);
  });

  it("is added ready to use", () => {
    const c = newComponent("symbols", doc(), fieldOptions(snap, null));
    expect(c.kind).toBe("symbols");
    expect(c.field).toBeTruthy();
    expect(c.shape).toBe("star");
  });
});

describe("worst case", () => {
  it("takes the longest name and text and the biggest number of the type's cards", () => {
    const ty = typeOf(ember);
    const text = ty.data.fields.find((f) => f.kind === "longText")!.id;
    const list: Card[] = [
      { ...ember, id: "a", name: "A very long name for a card", values: { [numberField]: 99, [text]: "short" } },
      { ...ember, id: "b", name: "B", values: { [numberField]: 100, [text]: "a much longer text than the other one" } },
      { ...ember, id: "c", cardTypeId: "other", name: "The longest name of all but of another type", values: {} },
    ];
    const w = worstCaseCard(list, ty, snap);
    expect(w.name).toBe("A very long name for a card");
    expect(w.values[numberField]).toBe(100);
    expect(w.values[text]).toBe("a much longer text than the other one");
    // Nothing on a card for a field: a sample stands in.
    expect(worstCaseCard([], ty, snap).name).toBe("Sample card");
  });

  it("names the layers whose text does not fit", () => {
    const small = baseComponent({ id: "n", kind: "text", name: "Name", field: "name", w: 60, h: 20 });
    const big = baseComponent({ id: "m", kind: "text", name: "Big", field: "name", w: 700, h: 200 });
    const long = { ...ember, name: "An extraordinarily long name" };
    expect(overflowing(doc(small, big), long, snap).map((c) => c.name)).toEqual(["Name"]);
    expect(overflowing(doc({ ...small, hidden: true }), long, snap)).toEqual([]);
    // One line that only runs into the padding is fine.
    expect(overflowing(doc(baseComponent({ id: "t", kind: "text", field: "name", w: 700, h: 56, padding: 18, font: { ...small.font, size: 28, minSize: 18 } })), long, snap)).toEqual([]);
  });
});

describe("saved frames", () => {
  const ty = typeOf(ember);
  it("matches fields by key, then label, then kind", () => {
    const numbers = ty.data.fields.filter((f) => f.kind === "number");
    const m = matchFields(
      [
        { id: "power", label: "Power", kind: "number" },
        { id: numbers[0].id, label: "?", kind: "number" },
        { id: "nothing", label: "Nope", kind: "xValue" },
      ],
      { ...ty, data: { ...ty.data, fields: ty.data.fields.filter((f) => f.kind !== "xValue") } },
    );
    expect(m.get(numbers[0].id)).toBe(numbers[0].id);
    expect(m.get("power")).toBe(numbers[1].id);
    expect(m.has("nothing")).toBe(false);
  });

  it("rewires a frame to another card type and hides layers with no match", () => {
    const data = doc(
      baseComponent({ id: "p", kind: "text", field: "power", text: "+{power}", showWhen: [{ field: "power", op: "atLeast", value: 1 }] }),
      baseComponent({ id: "q", kind: "text", name: "Mystery", field: "mystery", showWhen: [{ field: "mystery", op: "notEmpty" }] }),
      baseComponent({ id: "n", kind: "text", field: "name" }),
      baseComponent({ id: "a", kind: "text", field: "artist" }),
    );
    const only = { ...ty, data: { ...ty.data, fields: ty.data.fields.filter((f) => f.id === numberField) } };
    const r = fitFrame(data, [{ id: "power", label: "Power", kind: "number" }, { id: "mystery", label: "Mystery", kind: "tags" }], only);
    const [p, q, n, a] = r.data.components;
    expect([p.field, p.text, p.showWhen[0].field]).toEqual([numberField, `+{${numberField}}`, numberField]);
    expect([q.field, q.hidden, q.showWhen]).toEqual([null, true, []]);
    expect([n.field, n.hidden, a.field, a.hidden]).toEqual(["name", false, "artist", false]);
    expect(r.unmatched).toEqual(["Mystery"]);
    expect(frameFields(snap, null).some((f) => ["name", "type", "artist"].includes(f.id))).toBe(false);
  });
});

describe("playtest slips", () => {
  beforeEach(() => {
    looks.printedSlips.mockReset();
  });

  it("changes its mark only when the text changes", () => {
    const s = slipFor(ember, snap, []);
    expect(slipMark(s, {})).toBe("new");
    expect(slipMark(s, { [ember.id]: s.print })).toBeNull();
    const art = slipFor({ ...ember, values: { ...ember.values, [imageField]: "other" } }, snap, []);
    expect(art.print).toBe(s.print);
    const stat = slipFor({ ...ember, values: { ...ember.values, [numberField]: 77 } }, snap, []);
    expect(slipMark(stat, { [ember.id]: s.print })).toBe("changed");
    expect(fingerprint("a")).not.toBe(fingerprint("b"));
  });

  it("writes plain, safe text", () => {
    const text = typeOf(ember).data.fields.find((f) => f.kind === "longText")!.id;
    const s = slipFor({ ...ember, name: "Tom & <Jerry>", values: { ...ember.values, [text]: "**Bold** [color=#ff0000]red[/color]" } }, snap, []);
    const svg = slipSvg(s, "changed", snap);
    expect(svg).toContain("Tom &amp; &lt;Jerry&gt;");
    expect(svg).toContain("CHANGED");
    expect(svg).not.toContain("#ff0000");
    expect(new DOMParser().parseFromString(svg, "image/svg+xml").querySelector("parsererror")).toBeNull();
    expect(slipSvg(s, null, snap)).not.toContain("CHANGED");
  });

  it("prints only what changed, unless asked for all", async () => {
    const fire = named("Fireball");
    looks.printedSlips.mockResolvedValue({ [ember.id]: slipFor(ember, snap, []).print });
    const user = userEvent.setup();
    render(<PrintSheetDialog studio deckName="D" entries={[{ cardId: ember.id, count: 2 }, { cardId: fire.id, count: 3 }]} leaderId={null} cards={byId} snap={snap} onClose={vi.fn()} onDone={vi.fn()} />);
    const dialog = screen.getByRole("dialog");
    await user.selectOptions(within(dialog).getByLabelText("Print as"), "slips");
    expect(await within(dialog).findByLabelText("Changes")).toHaveTextContent("1 new, 0 changed, 1 the same");
    expect(within(dialog).getByLabelText("Print summary")).toHaveTextContent("3 slips on 1 sheet.");
    await user.selectOptions(within(dialog).getByLabelText("Print"), "every");
    expect(within(dialog).getByLabelText("Print summary")).toHaveTextContent("5 slips");
  });
});

describe("Tabletop Simulator export", () => {
  it("keeps sheets inside the image limit with a place for the hidden card", () => {
    for (const n of [2, 5, 30, 41, 70]) {
      const g = bestGrid(n, 750, 1050);
      expect(g.cols * g.rows).toBeGreaterThanOrEqual(n);
      expect(g.cols).toBeLessThanOrEqual(10);
      expect(g.rows).toBeLessThanOrEqual(7);
      expect(g.cols * 750 * g.scale).toBeLessThanOrEqual(MAX_SIDE + 1);
      expect(g.rows * 1050 * g.scale).toBeLessThanOrEqual(MAX_SIDE + 1);
    }
    expect(bestGrid(2, 750, 1050)).toEqual({ cols: 2, rows: 2, scale: 1 });
  });

  it("splits long decks, and keeps sizes and double-sided cards apart", () => {
    const t = emptyTemplate();
    const one = (i: number, template = t, back = false) => ({ card: { ...ember, id: `c${i}` }, template, back: back ? { card: ember, template: t } : null, count: 1 });
    const many = Array.from({ length: 30 }, (_, i) => one(i));
    expect(planSheets(many, "sharp").map((s) => s.cards.length)).toEqual([29, 1]);
    expect(planSheets(many, "few").map((s) => s.cards.length)).toEqual([30]);
    const mixed = planSheets([one(1), one(2, emptyTemplate(1050, 750)), one(3, t, true)], "sharp");
    expect(mixed.map((s) => [s.sideways, s.doubleSided, s.width, s.height])).toEqual([
      [false, false, 750, 1050],
      [true, false, 750, 1050],
      [false, true, 750, 1050],
    ]);
  });

  it("builds a deck with every copy and the leader beside it", () => {
    const fire = named("Fireball");
    const { list } = ttsCards([{ cardId: ember.id, count: 3 }, { cardId: fire.id, count: 2 }], byId, snap);
    const sheets = planSheets(list, "sharp");
    const o = savedObject("My deck", sheets, sheets.map(() => ({ face: "file:///C:/f.jpg", back: "file:///C:/b.jpg" })), ember.id, snap) as { ObjectStates: Record<string, unknown>[] };
    const [deck, leader] = o.ObjectStates;
    expect(deck.Name).toBe("DeckCustom");
    expect((deck.DeckIDs as number[]).length).toBe(4);
    expect((deck.ContainedObjects as { Nickname: string; CardID: number }[]).map((c) => c.CardID)).toEqual(deck.DeckIDs);
    expect(leader.Nickname).toBe("Ember Scout");
    for (const id of deck.DeckIDs as number[]) expect(Object.keys(deck.CustomDeck as object)).toContain(String(Math.floor(id / 100)));
    expect(fileUrl("C:\\Decks\\a.jpg")).toBe("file:///C:\\Decks\\a.jpg");
    expect(fileUrl("/home/me/a.jpg")).toBe("file:///home/me/a.jpg");
  });

  it("sums up the deck before saving", () => {
    render(<TabletopSimDialog deckName="D" entries={[{ cardId: ember.id, count: 4 }]} leaderId={ember.id} cards={byId} snap={snap} onClose={vi.fn()} onDone={vi.fn()} />);
    expect(screen.getByLabelText("Sheet summary")).toHaveTextContent("5 cards, 1 different, on 1 sheet, each card 750 pixels wide.");
  });
});
