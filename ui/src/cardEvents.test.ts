import { beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import { api, onCardsChanged } from "./api/client";

describe("card change notifications", () => {
  beforeEach(() => invoke.mockReset().mockResolvedValue({}));

  it("tells card lists after commands that change cards, not after reads", async () => {
    const seen = vi.fn();
    const off = onCardsChanged(seen);
    await api.listCards({});
    await api.getSetup();
    expect(seen).not.toHaveBeenCalled();
    await api.saveCard({ id: null, cardTypeId: "t", name: "New", values: {} });
    await api.trashCards(["x"]);
    await api.openProject("p");
    expect(seen).toHaveBeenCalledTimes(3);
    off();
    await api.saveCard({ id: null, cardTypeId: "t", name: "New", values: {} });
    expect(seen).toHaveBeenCalledTimes(3);
  });

  it("does not notify when the command fails", async () => {
    const seen = vi.fn();
    const off = onCardsChanged(seen);
    invoke.mockRejectedValueOnce({ kind: "validation", message: "no" });
    await expect(api.saveCard({ id: null, cardTypeId: "t", name: "", values: {} })).rejects.toBeTruthy();
    expect(seen).not.toHaveBeenCalled();
    off();
  });
});
