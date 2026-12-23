// A card's history: what differs between two states, and the dialog that
// shows, names and puts back an earlier one.
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { CARD_BACK_KEY, CARD_VERSIONS_KEY, CARD_VISUALS_KEY, type Card } from "./api/types";
import type { CardState } from "./studio/api";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";

const mockStudio = vi.hoisted(() => ({ cardHistory: vi.fn(), noteCardState: vi.fn(), restoreCardState: vi.fn() }));
vi.mock("./studio/api", () => ({ studioApi: mockStudio }));

import { CardHistoryDialog } from "./cards/CardHistoryDialog";
import { cardDifferences } from "./cards/cardDiff";

const snap = demoSnapshot();
const scout = demoCards().find((c) => c.name === "Ember Scout")!;
const change = (patch: Partial<Card>, values: Record<string, unknown> = {}): Card => ({ ...scout, ...patch, values: { ...scout.values, ...values } });

describe("cardDifferences", () => {
  it("names fields as the card shows them, and ignores what only reads differently", () => {
    expect(cardDifferences(scout, scout, snap)).toEqual([]);
    // An empty field is the same as a missing one, and key order means nothing.
    expect(cardDifferences(change({}, { gone: "" }), scout, snap)).toEqual([]);
    expect(cardDifferences(change({ layout: { a: { hidden: true, fontSize: 9 } } }), change({ layout: { a: { fontSize: 9, hidden: true } } }), snap)).toEqual([]);
    expect(cardDifferences(change({ name: "Old" }, { attack: 9 }), scout, snap)).toEqual([
      { label: "Name", from: "Old", to: "Ember Scout" },
      { label: "Attack", from: "9", to: String(scout.values.attack) },
    ]);
  });

  it("covers the parts that are not fields", () => {
    const next = change({ templateId: snap.templates[1].id, layout: { a: { hidden: true } } }, { [CARD_BACK_KEY]: { mode: "face", name: "Night", values: {} }, [CARD_VERSIONS_KEY]: [{ id: "f", name: "Full art", values: {} }], [CARD_VISUALS_KEY]: { played: {} } });
    const labels = cardDifferences(scout, next, snap).map((d) => `${d.label}: ${d.from} > ${d.to}`);
    expect(labels).toEqual([`Template: The card type's > ${snap.templates[1].name}`, "Adjustments to the look:  > Some", "Back side:  > Night", "Versions:  > Full art", "Visual effects:  > Set"]);
  });

  it("says when something changed that its short text does not show", () => {
    const ability = (n: number) => [{ id: "a", name: "Spark", effects: [n] }];
    const field = snap.cardTypes.find((t) => t.id === scout.cardTypeId)!.data.fields.find((f) => f.kind === "abilities");
    if (!field) throw new Error("the demo unit has abilities");
    expect(cardDifferences(change({}, { [field.id]: ability(1) }), change({}, { [field.id]: ability(2) }), snap)).toEqual([{ label: field.label, from: "Spark", to: "Spark (changed inside)" }]);
  });
});

describe("CardHistoryDialog", () => {
  const states: CardState[] = [
    { id: 2, note: "", savedAt: "2026-01-02T00:00:00Z", card: change({ name: "Ember Runner" }) },
    { id: 1, note: "First try", savedAt: "2026-01-01T00:00:00Z", card: change({ name: "Ember Runner" }, { attack: 9 }) },
  ];
  const props = { card: scout, snap, assets: [], dirty: false, readOnly: false, onClose: vi.fn(), onRestored: vi.fn() };
  beforeEach(() => {
    vi.clearAllMocks();
    mockStudio.cardHistory.mockResolvedValue(states);
    mockStudio.noteCardState.mockResolvedValue(undefined);
  });

  it("compares, names and puts back a state", async () => {
    const user = userEvent.setup();
    render(<CardHistoryDialog {...props} />);
    const list = await screen.findByRole("list", { name: "Earlier saves" });
    const [newest, first] = within(list).getAllByRole("button");
    expect(newest).toHaveTextContent("Then changed: Name");
    expect(first).toHaveTextContent("First try");
    expect(first).toHaveTextContent("Then changed: Attack");
    await user.click(first);
    const table = screen.getByRole("table", { name: "Differences" });
    expect(within(table).getAllByRole("row")).toHaveLength(3);

    const name = screen.getByLabelText("Name this one");
    expect(name).toHaveValue("First try");
    await user.clear(name);
    await user.type(name, "Strong");
    await user.click(screen.getByRole("button", { name: "Save name" }));
    expect(mockStudio.noteCardState).toHaveBeenCalledWith(scout.id, 1, "Strong");

    mockStudio.restoreCardState.mockRejectedValueOnce(new Error("Attack must be between 0 and 5"));
    await user.click(screen.getByRole("button", { name: "Put this one back" }));
    expect(await screen.findByText(/between 0 and 5/)).toBeInTheDocument();
    expect(props.onRestored).not.toHaveBeenCalled();
    mockStudio.restoreCardState.mockResolvedValueOnce(states[1].card);
    await user.click(screen.getByRole("button", { name: "Put this one back" }));
    await waitFor(() => expect(props.onRestored).toHaveBeenCalledWith(states[1].card, expect.stringContaining("Put back the card")));
  });

  it("waits while there are unsaved changes, and says when there is nothing yet", async () => {
    const { unmount } = render(<CardHistoryDialog {...props} dirty />);
    expect(await screen.findByText(/Save or undo your changes/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Put this one back" })).toBeDisabled();
    unmount();
    mockStudio.cardHistory.mockResolvedValue([]);
    render(<CardHistoryDialog {...props} />);
    expect(await screen.findByText(/Nothing yet/)).toBeInTheDocument();
  });
});
