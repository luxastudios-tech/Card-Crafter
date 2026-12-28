import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { ArtFile } from "./api/looks";
import type { Card } from "./api/types";

const looks = vi.hoisted(() => ({ findArtwork: vi.fn(), previewArtwork: vi.fn(), applyArtwork: vi.fn(), setCardImages: vi.fn() }));
vi.mock("./api/looks", () => ({ looksApi: looks }));
const client = vi.hoisted(() => ({ api: { listCards: vi.fn(), listAssets: vi.fn(async () => []) } }));
vi.mock("./api/client", async (orig) => ({ ...(await orig<object>()), api: client.api, assetUrl: (id: string) => `asset:${id}` }));
const picks = vi.hoisted(() => ({ pickFolder: vi.fn(), pickFiles: vi.fn() }));
vi.mock("./api/dialogs", () => ({ dialogs: picks }));

import { artPlaces, cleanedName, matchArt, plainName } from "./cards/artMatch";
import { artResult, BulkArtworkModal } from "./cards/BulkArtwork";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";

const snap = demoSnapshot();
const base = demoCards().find((c) => c.name === "Ember Scout")!;
const image = snap.cardTypes.find((t) => t.id === base.cardTypeId)!.data.fields.find((f) => f.kind === "image")!.id;
const card = (id: string, name: string, values: Card["values"] = {}): Card => ({ ...base, id, name, values });
const file = (fileName: string): ArtFile => ({ path: `/art/${fileName}`, fileName, name: fileName.replace(/\.\w+$/, ""), sizeBytes: 10 });
const cards = [
  card("1", "Ember Scout", { [image]: "old" }),
  card("2", "Solaron, Dawnstorm Herald", { $back: { name: "Night", values: {} } }),
  card("3", "Fall Back"),
  card("4", "Élan & Fury"),
  card("5", "Twin"),
  card("6", "Twin"),
  card("7", "Stone Wall"),
  card("8", "Stone Ward"),
];
const matched = (...names: string[]) => matchArt(names.map(file), artPlaces(cards, snap)).map((m) => [m.place?.label ?? null, m.how, m.use]);

describe("matching pictures to cards", () => {
  it("ignores case, accents, spaces and punctuation", () => {
    expect(plainName("Élan & Fury")).toBe("elanandfury");
    expect(matched("ember_scout.png", "elan-and-fury.jpg", "SolaronDawnstormHerald.webp")).toEqual([
      ["Ember Scout", "exact", true],
      ["Élan & Fury", "exact", true],
      ["Solaron, Dawnstorm Herald", "exact", true],
    ]);
  });

  it("takes numbers and words such as v2 or final off the name", () => {
    expect(cleanedName("012 - Ember Scout final v2 (1)")).toBe("Ember Scout");
    expect(matched("012_Ember Scout_art-v3.png")).toEqual([["Ember Scout", "likely", true]]);
  });

  it("finds backs, and leaves a card whose own name ends in back", () => {
    expect(matched("Solaron Dawnstorm Herald (back).png", "Fall Back.png", "Stone Wall back.png")).toEqual([
      ["Solaron, Dawnstorm Herald (back)", "exact", true],
      ["Fall Back", "exact", true],
      [null, null, false],
    ]);
  });

  it("proposes a similar name without ticking it, and none when two are as close", () => {
    expect(matched("Embr Scot.png", "Stone Wal.png", "Stone Wa.png", "holiday.png")).toEqual([
      ["Ember Scout", "similar", false],
      ["Stone Wall", "similar", false],
      [null, null, false],
      [null, null, false],
    ]);
  });

  it("ticks the surest of several files for one card, and sends one file to every card of that name", () => {
    expect(matched("Ember Scout v2.png", "Ember Scout.png")).toEqual([
      ["Ember Scout", "likely", false],
      ["Ember Scout", "exact", true],
    ]);
    expect(artPlaces(cards, snap).find((p) => p.label === "Twin")!.targets.map((t) => t.cardId)).toEqual(["5", "6"]);
  });
});

describe("Import artwork", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    client.api.listCards.mockResolvedValue(cards);
    client.api.listAssets.mockResolvedValue([]);
    looks.previewArtwork.mockRejectedValue(new Error("no preview in tests"));
    picks.pickFolder.mockResolvedValue("/art");
    looks.findArtwork.mockResolvedValue({ files: [file("Ember Scout.png"), file("Stone Wal.png"), file("holiday.png")], others: 1, cutShort: false });
    looks.applyArtwork.mockResolvedValue({ imported: 2, reused: 0, updated: 2, problems: [], before: [] });
  });
  const open = async () => {
    const onDone = vi.fn();
    const user = userEvent.setup();
    render(<BulkArtworkModal snap={snap} onClose={() => {}} onDone={onDone} />);
    await waitFor(() => expect(screen.getByRole("button", { name: "Choose folder…" })).toBeEnabled());
    await user.click(screen.getByRole("button", { name: "Choose folder…" }));
    await screen.findByText("Ember Scout.png");
    return { user, onDone };
  };

  it("applies only what is ticked, with a card typed for a picture that had none", async () => {
    const { user, onDone } = await open();
    expect(screen.getByLabelText("Import summary")).toHaveTextContent("1 picture for 1 card, 1 replacing a picture");
    await user.type(screen.getByLabelText("Card for holiday.png"), "twin");
    expect(screen.getByLabelText("Import summary")).toHaveTextContent("2 pictures for 3 cards");
    await user.click(screen.getByRole("button", { name: "Apply to 3 cards" }));
    await waitFor(() => expect(onDone).toHaveBeenCalled());
    expect(looks.applyArtwork).toHaveBeenCalledWith([
      { path: "/art/Ember Scout.png", targets: [{ cardId: "1", field: image, back: false }] },
      {
        path: "/art/holiday.png",
        targets: [
          { cardId: "5", field: image, back: false },
          { cardId: "6", field: image, back: false },
        ],
      },
    ]);
  });

  it("can leave cards that already have a picture", async () => {
    const { user } = await open();
    await user.click(screen.getByLabelText("Leave cards that already have a picture"));
    expect(screen.getByText("Keeps its picture")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Apply to 0 cards" })).toBeDisabled();
    await user.click(screen.getByLabelText("Use Stone Wal.png"));
    expect(screen.getByRole("button", { name: "Apply to 1 card" })).toBeEnabled();
  });

  it("filters to the pictures without a card, and gives a card to one file at a time", async () => {
    const { user } = await open();
    await user.selectOptions(screen.getByLabelText("Show"), "none");
    const list = screen.getByRole("list", { name: "Pictures" });
    expect(within(list).getAllByRole("listitem")).toHaveLength(1);
    await user.selectOptions(screen.getByLabelText("Show"), "all");
    const box = screen.getByLabelText("Card for Stone Wal.png");
    await user.clear(box);
    await user.type(box, "Ember Scout");
    expect(screen.getByLabelText("Use Ember Scout.png")).not.toBeChecked();
    expect(screen.getByLabelText("Use Stone Wal.png")).toBeChecked();
  });

  it("says what happened", () => {
    expect(artResult({ imported: 1, reused: 2, updated: 3, problems: ["x.png: not a picture"], before: [] })).toBe("Set pictures on 3 cards (1 new picture, 2 already in the project). Not done: x.png: not a picture.");
  });
});
