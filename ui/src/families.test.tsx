// Template families: what a variation changed, making one, and taking the
// base's changes over.
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { FamilyLink, VariationUpdate } from "./api/looks";
import type { SetupItem, SetupSnapshot, TemplateData } from "./api/types";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";
import { config, info, projectView } from "./test/fixtures";

const names = ["getAppInfo", "getConfig", "currentProject", "listAssets", "getSetup", "queryCards", "saveSetupItem", "publishTemplate", "templateUpdatePreview", "getTemplateVersion", "logFrontendError"];
const mockApi = vi.hoisted(() => ({}) as Record<string, ReturnType<typeof vi.fn>>);
vi.mock("./api/client", async (orig) => ({ ...(await orig<typeof import("./api/client")>()), api: mockApi }));
const looks = vi.hoisted(() => ({ listFrames: vi.fn(), templateFamilies: vi.fn(), variationBase: vi.fn(), createVariation: vi.fn(), followTemplate: vi.fn(), variationUpdates: vi.fn(), updateVariations: vi.fn() }));
vi.mock("./api/looks", () => ({ looksApi: looks }));
vi.mock("./api/dialogs", () => ({ dialogs: {} }));

import { App } from "./App";
import { byFamily, clashText, ownParts, sameLook } from "./templates/families";

const demo = demoSnapshot();
const base = demo.templates.find((t) => t.name === "Unit frame")!;
const version = (id: string, n: number, data: TemplateData) => ({ templateId: id, version: n, data, note: "", createdAt: "" });
/** The unit frame with another title size, as a variation of it. */
const bossData: TemplateData = { ...base.data, components: base.data.components.map((c) => (c.id === "name" ? { ...c, x: c.x + 40 } : c)) };
const boss: SetupItem<TemplateData> = { ...base, id: "boss", name: "Boss frame", isDemo: false, data: bossData };
const info1 = demo.templateInfo.find((i) => i.id === base.id)!;
const snap: SetupSnapshot = {
  ...demo,
  templates: [...demo.templates, boss],
  templateInfo: [...demo.templateInfo, { ...info1, id: "boss", latestVersion: 1, cardCount: 2, outdatedCount: 0, hasDraftChanges: false }],
  templateVersions: [...demo.templateVersions, version("boss", 1, bossData)],
};
const link: FamilyLink = { templateId: "boss", baseId: base.id, baseVersion: 1, latestBaseVersion: 1 };
const behind: FamilyLink = { ...link, latestBaseVersion: 2 };
const update: VariationUpdate = { templateId: "boss", name: "Boss frame", fromVersion: 1, toVersion: 2, before: bossData, after: { ...bossData, cornerRadius: 0 }, unchanged: false, hasDraft: true, clashes: [{ componentId: "name", name: "Name", kind: "changed", settings: ["x", "y", "font.size"] }] };

beforeEach(() => {
  for (const n of names) mockApi[n] = vi.fn();
  Object.values(looks).forEach((f) => f.mockReset());
  localStorage.clear();
  mockApi.getAppInfo.mockResolvedValue(info);
  mockApi.getConfig.mockResolvedValue(config);
  mockApi.currentProject.mockResolvedValue(projectView);
  mockApi.listAssets.mockResolvedValue([]);
  mockApi.getSetup.mockResolvedValue(snap);
  mockApi.queryCards.mockResolvedValue({ cards: demoCards(), total: 0 });
  mockApi.logFrontendError.mockResolvedValue(undefined);
  looks.listFrames.mockResolvedValue({ frames: [], problems: [] });
  looks.templateFamilies.mockResolvedValue([link]);
  looks.variationBase.mockImplementation(async (id: string) => (id === "boss" ? version(base.id, 1, base.data) : null));
});
function go(hash: string) {
  window.location.hash = hash;
  return render(<App />);
}

describe("what a variation changed", () => {
  it("tells its own layers from the base's, whatever the order of their settings", () => {
    expect(sameLook({ a: 1, b: null }, { a: 1 })).toBe(true);
    const flipped = Object.fromEntries(Object.entries(base.data.components[0]).reverse()) as unknown as (typeof base.data.components)[0];
    const extra = { ...base.data.components[0], id: "extra" };
    const own = ownParts({ ...bossData, description: "Other words", components: [flipped, ...bossData.components.slice(2), extra] }, base.data);
    expect(own.changed.map((c) => c.id)).toEqual(["name"]);
    expect(own.added.map((c) => c.id)).toEqual(["extra"]);
    expect(own.removed.map((c) => c.id)).toEqual([base.data.components[1].id]);
    expect(own.card).toBe(false);
    expect(ownParts({ ...base.data, width: 800 }, base.data).card).toBe(true);
  });

  it("puts variations right after their base and keeps one whose base is gone", () => {
    const list = byFamily([boss, ...demo.templates], [link, { ...link, templateId: demo.templates[1].id, baseId: "gone" }]);
    expect(list).toHaveLength(demo.templates.length + 1);
    const at = list.findIndex((x) => x.item.id === base.id);
    expect(list[at + 1].item.id).toBe("boss");
    expect(list[at + 1].base?.id).toBe(base.id);
    expect(list.find((x) => x.item.id === demo.templates[1].id)?.base).toBeUndefined();
  });

  it("says a clash in words", () => {
    expect(clashText(update.clashes[0])).toBe("Name: both changed the position, text size. This variation keeps its own.");
    expect(clashText({ name: "", kind: "changed", settings: ["background"] })).toMatch(/^The card itself: both changed the background/);
  });
});

describe("template family screens", () => {
  it("makes a variation for another card type from the published base", async () => {
    const user = userEvent.setup();
    go("#/templates");
    const list = await screen.findByRole("list", { name: "Templates" });
    expect(within(list).getByText("Variation of Unit frame")).toBeInTheDocument();
    const tile = within(list).getByRole("button", { name: "Open Unit frame" }).closest("li")!;
    await user.click(within(tile).getByRole("button", { name: "New variation" }));
    const dialog = screen.getByRole("dialog", { name: "New variation of Unit frame" });
    await user.type(within(dialog).getByLabelText("Name"), "Tactic frame");
    const tactic = snap.cardTypes.find((t) => t.data.templateId !== base.id)!;
    await user.selectOptions(within(dialog).getByLabelText("Made for"), tactic.id);
    looks.createVariation.mockResolvedValue({ ...boss, id: "new" });
    await user.click(within(dialog).getByRole("button", { name: "Create and open" }));
    const [id, name, data] = looks.createVariation.mock.calls[0];
    expect([id, name]).toEqual([base.id, "Tactic frame"]);
    expect(data.components).toHaveLength(base.data.components.length);
    expect(mockApi.saveSetupItem).not.toHaveBeenCalled();
  });

  it("keeps a copy of a variation in the family", async () => {
    const user = userEvent.setup();
    go("#/templates");
    const list = await screen.findByRole("list", { name: "Templates" });
    const tile = within(list).getByRole("button", { name: "Open Boss frame" }).closest("li")!;
    looks.createVariation.mockResolvedValue({ ...boss, id: "copy" });
    await user.click(within(tile).getByRole("button", { name: "Duplicate" }));
    expect(looks.createVariation).toHaveBeenCalledWith(base.id, "Boss frame (copy)", bossData, "boss");
  });

  it("shows what is its own and resets a layer to the base", async () => {
    const user = userEvent.setup();
    go("#/templates/boss");
    const bar = await screen.findByRole("region", { name: "Template family" });
    const reset = within(bar).getByRole("button", { name: "Reset selected to base" });
    expect(reset).toBeDisabled();
    await user.click(within(bar).getByRole("button", { name: "Name" }));
    await user.click(reset);
    expect(within(bar).getByText(/It looks the same so far/)).toBeInTheDocument();
    mockApi.saveSetupItem.mockImplementation(async (_k: string, x: { data: TemplateData }) => ({ ...boss, data: x.data }));
    await user.click(screen.getByRole("button", { name: "Save draft" }));
    expect(mockApi.saveSetupItem.mock.calls[0][1].data.components).toEqual(base.data.components);
  });

  it("offers the variations a new version of the base, and says what they keep", async () => {
    const user = userEvent.setup();
    const draft = { ...snap, templateInfo: snap.templateInfo.map((i) => (i.id === base.id ? { ...i, hasDraftChanges: true, outdatedCount: 0 } : i)) };
    mockApi.getSetup.mockResolvedValue(draft);
    mockApi.publishTemplate.mockResolvedValue(2);
    go(`#/templates/${base.id}`);
    expect(await screen.findByText(/They follow what you publish here/)).toBeInTheDocument();
    await user.click(await screen.findByRole("button", { name: "Publish…" }));
    looks.templateFamilies.mockResolvedValue([behind]);
    looks.variationUpdates.mockResolvedValue([update]);
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Publish" }));
    const dialog = await screen.findByRole("dialog", { name: "Take the changes of Unit frame over?" });
    expect(await within(dialog).findByText(/both changed the position, text size/)).toBeInTheDocument();
    expect(within(dialog).getByText(/unpublished changes/)).toBeInTheDocument();
    looks.updateVariations.mockResolvedValue(["boss"]);
    looks.templateFamilies.mockResolvedValue([{ ...behind, baseVersion: 2 }]);
    mockApi.getSetup.mockResolvedValue({ ...draft, templateInfo: draft.templateInfo.map((i) => (i.id === "boss" ? { ...i, latestVersion: 2, outdatedCount: 2 } : i)) });
    await user.click(within(dialog).getByRole("button", { name: "Update it" }));
    expect(looks.updateVariations).toHaveBeenCalledWith(base.id, ["boss"]);
    const done = await screen.findByRole("dialog", { name: "Variations updated" });
    // The cards of the variation are the next step.
    mockApi.templateUpdatePreview.mockResolvedValue({ templateId: "boss", version: 2, upToDate: 0, cards: [] });
    mockApi.getTemplateVersion.mockResolvedValue(version("boss", 2, bossData));
    await user.click(within(done).getByRole("button", { name: "Review cards of Boss frame" }));
    expect(await screen.findByRole("dialog", { name: "Update cards to version 2?" })).toBeInTheDocument();
  });

  it("does not take changes over a variation's unsaved work", async () => {
    const user = userEvent.setup();
    looks.templateFamilies.mockResolvedValue([behind]);
    go("#/templates/boss");
    const take = await screen.findByRole("button", { name: "Take its changes over…" });
    expect(take).toBeEnabled();
    await user.click(screen.getByRole("button", { name: "Card field" }));
    expect(take).toBeDisabled();
  });

  it("lets a template follow another one and stop again", async () => {
    const user = userEvent.setup();
    looks.templateFamilies.mockResolvedValue([]);
    looks.variationBase.mockResolvedValue(null);
    go("#/templates/boss");
    await user.click(await screen.findByRole("button", { name: "Follow another template…" }));
    const dialog = screen.getByRole("dialog", { name: "Follow another template" });
    await user.selectOptions(within(dialog).getByLabelText("Template to follow"), base.id);
    looks.templateFamilies.mockResolvedValue([link]);
    looks.variationBase.mockResolvedValue(version(base.id, 1, base.data));
    await user.click(within(dialog).getByRole("button", { name: "Follow" }));
    expect(looks.followTemplate).toHaveBeenCalledWith("boss", base.id);
    await user.click(await screen.findByRole("button", { name: "Stop following" }));
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Stop following" }));
    await waitFor(() => expect(looks.followTemplate).toHaveBeenLastCalledWith("boss", null));
  });
});
