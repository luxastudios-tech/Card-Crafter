// The checkpoints dialog: naming a moment, what changed since, and putting
// back only the ticked cards.
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";

const mockStudio = vi.hoisted(() => Object.fromEntries(["checkpoints", "createCheckpoint", "renameCheckpoint", "deleteCheckpoint", "compareCheckpoint", "restoreCheckpointCards"].map((k) => [k, vi.fn()])));
vi.mock("./studio/api", () => ({ studioApi: mockStudio }));

import { CheckpointsDialog } from "./cards/CheckpointsDialog";

const snap = demoSnapshot();
const [scout, fireball, golem] = ["Ember Scout", "Fireball", "Iron Golem"].map((n) => demoCards().find((c) => c.name === n)!);
const point = { id: 1, name: "Before the Fire rework", createdAt: "2026-12-01T10:00:00Z", cards: 119 };
const compared = { changed: [{ before: scout, now: { ...scout, name: "Ember Captain" } }, { before: fireball, now: { ...fireball, name: "Fire Storm" } }], gone: [{ before: golem, inTrash: false }], added: [{ ...scout, id: "n", name: "New Card" }], unchanged: 116 };

function open(readOnly = false) {
  const onRestored = vi.fn();
  render(<CheckpointsDialog snap={snap} readOnly={readOnly} onClose={() => undefined} onRestored={onRestored} />);
  return { onRestored, user: userEvent.setup(), dialog: screen.getByRole("dialog", { name: "Checkpoints" }) };
}

describe("CheckpointsDialog", () => {
  beforeEach(() => {
    Object.values(mockStudio).forEach((f) => f.mockReset());
    mockStudio.checkpoints.mockResolvedValue([point]);
    mockStudio.compareCheckpoint.mockResolvedValue(compared);
  });

  it("makes a first checkpoint", async () => {
    mockStudio.checkpoints.mockResolvedValueOnce([]);
    mockStudio.createCheckpoint.mockResolvedValue(point);
    const { user, dialog } = open();
    expect(await within(dialog).findByText("No checkpoints yet.")).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Make checkpoint" })).toBeDisabled();
    await user.type(within(dialog).getByLabelText("Name this moment"), "Before the Fire rework{Enter}");
    expect(mockStudio.createCheckpoint).toHaveBeenCalledWith("Before the Fire rework");
    expect(await within(dialog).findByText(/Kept 119 cards/)).toBeInTheDocument();
    expect(within(dialog).getByRole("list", { name: "Checkpoints" })).toHaveTextContent("Before the Fire rework");
  });

  it("says what changed and puts back only the ticked cards", async () => {
    const { user, dialog, onRestored } = open();
    const rows = await within(dialog).findByRole("list", { name: "Cards that changed" });
    expect(within(dialog).getByRole("status")).toHaveTextContent("2 changed, 1 removed, 1 new, 116 the same");
    expect(within(rows).getAllByRole("listitem").map((l) => l.textContent)).toEqual(["Ember Scout Name", "Fireball Name", "Iron Golem Deleted for good"]);
    expect(within(dialog).getByRole("button", { name: "Put back cards" })).toBeDisabled();
    await user.click(within(rows).getByRole("button", { name: "Ember Scout" }));
    expect(within(dialog).getByRole("group", { name: "Ember Scout, then and now" })).toHaveTextContent("Name: Ember Scout then, Ember Captain now");

    await user.click(within(rows).getByLabelText("Put back Ember Scout"));
    await user.click(within(rows).getByLabelText("Put back Iron Golem"));
    mockStudio.restoreCheckpointCards.mockResolvedValue({ restored: [scout.id], failed: [{ id: golem.id, name: "Iron Golem", problems: ["choose a card type that exists"] }] });
    mockStudio.compareCheckpoint.mockResolvedValue({ ...compared, changed: [compared.changed[1]] });
    await user.click(within(dialog).getByRole("button", { name: "Put back 2 cards" }));
    expect(mockStudio.restoreCheckpointCards).toHaveBeenCalledWith(1, [scout.id, golem.id]);
    expect(await within(dialog).findByText(/1 card could not go back and stays as it is. Iron Golem: choose a card type/)).toBeInTheDocument();
    expect(onRestored).toHaveBeenCalledWith("Put back 1 card from “Before the Fire rework”.");
    await waitFor(() => expect(within(dialog).queryByLabelText("Put back Ember Scout")).not.toBeInTheDocument());
  });

  it("asks before deleting", async () => {
    const { user, dialog } = open();
    await user.click(await within(dialog).findByRole("button", { name: "Delete…" }));
    await user.click(within(screen.getByRole("dialog", { name: "Delete this checkpoint?" })).getByRole("button", { name: "Delete checkpoint" }));
    expect(mockStudio.deleteCheckpoint).toHaveBeenCalledWith(1, true);
  });

  it("only looks in a read-only project", async () => {
    const { dialog } = open(true);
    expect(await within(dialog).findByLabelText("Put back Ember Scout")).toBeDisabled();
    expect(within(dialog).queryByRole("button", { name: "Make checkpoint" })).not.toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: "Delete…" })).not.toBeInTheDocument();
  });
});
