import { fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Ability, SetupSnapshot } from "./api/types";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";
import { effectLibrary } from "./test/effectLibrary";

const mockApi = vi.hoisted(() => ({ effectLibrary: vi.fn(), listCards: vi.fn(), getSetup: vi.fn() }));
const mockRules = vi.hoisted(() => ({ saveSharedAbility: vi.fn(), deleteSharedAbility: vi.fn(), sharedAbilityUses: vi.fn() }));
vi.mock("./api/client", async (orig) => {
  const actual = await orig<typeof import("./api/client")>();
  return { ...actual, api: mockApi };
});
vi.mock("./effects/rulesApi", () => ({ rulesApi: mockRules }));

import { AbilityListEditor, abilityHints } from "./effects/AbilityEditor";
import { ABILITY_LIBRARY, missingBlanks, searchLibrary, startValues } from "./effects/abilityLibrary";
import { describeAbility } from "./effects/describe";
import { reloadEffectLibrary } from "./effects/library";
import { SharedAbilitiesSection } from "./effects/shared";

const snap = demoSnapshot();
const cardOptions = demoCards().map((c) => ({ value: c.id, label: c.name }));
const ctx = { snap, library: effectLibrary };

beforeEach(() => {
  Object.values(mockApi).forEach((f) => f.mockReset());
  Object.values(mockRules).forEach((f) => f.mockReset());
  mockApi.effectLibrary.mockResolvedValue(effectLibrary);
  mockApi.listCards.mockResolvedValue([]);
  mockApi.getSetup.mockResolvedValue(snap);
  mockRules.sharedAbilityUses.mockResolvedValue({});
  reloadEffectLibrary();
});

function Harness({ initial, onValue, setup = snap }: { initial: Ability[]; onValue: (v: Ability[]) => void; setup?: SetupSnapshot }) {
  const [v, setV] = useState(initial);
  return (
    <AbilityListEditor
      value={v}
      onChange={(n) => {
        setV(n);
        onValue(n);
      }}
      snap={setup}
    />
  );
}

describe("ability library", () => {
  it("fills every entry from the demo game without hints or gaps", async () => {
    const built = ABILITY_LIBRARY.map((e) => {
      const v = startValues(e, snap, cardOptions);
      expect(missingBlanks(e, v), e.id).toEqual([]);
      const a: Ability = { id: e.id, ...e.build(v, snap) };
      expect(abilityHints(a), e.id).toEqual([]);
      expect(describeAbility(a, ctx), e.id).not.toMatch(/undefined|NaN|cardforge\./);
      return a;
    });
    expect(new Set(built.map((a) => a.id)).size).toBe(built.length);
    // The core's tests check this same list, so every entry is known to save
    // and play. After changing the library, run this test with -u.
    await expect(`${JSON.stringify(built, null, 1)}\n`).toMatchFileSnapshot("../../crates/cardforge-core/tests/fixtures/ability_library.json");
  });

  it("finds entries by what people call them", () => {
    const first = (q: string) => searchLibrary(q)[0]?.id;
    expect(first("burn")).toMatch(/^burn/);
    expect(first("search your deck")).toBe("search-deck");
    expect(first("boost your team")).toBe("boost-team");
    expect(first("tutor")).toBe("search-deck");
    expect(searchLibrary("zzz")).toEqual([]);
  });

  it("adds a filled-in ability to the card", async () => {
    const user = userEvent.setup();
    let value: Ability[] = [];
    render(<Harness initial={[]} onValue={(v) => (value = v)} />);
    await user.click(screen.getByRole("button", { name: "Ability library…" }));
    const dialog = within(screen.getByRole("dialog"));
    await user.type(dialog.getByRole("searchbox"), "burn a card");
    await user.click(dialog.getByRole("button", { name: /^Burn a card/ }));
    const damage = dialog.getByLabelText("Damage");
    fireEvent.change(damage, { target: { value: "4" } });
    expect(dialog.getByLabelText("Library preview")).toHaveTextContent("deal 4 damage to one enemy card");
    await user.click(dialog.getByRole("button", { name: "Add to card" }));
    expect(value).toHaveLength(1);
    expect(value[0]).toMatchObject({ name: "Burn", trigger: { event: "played" }, steps: [{ effect: "cardforge.damage", params: { amount: 4, field: "health" }, target: "enemy" }] });
    expect(screen.queryByRole("dialog")).toBeNull();
  });
});

describe("shared abilities", () => {
  const study: Ability = { id: "s1", name: "Study", trigger: { event: "played", source: { who: "this" } }, steps: [{ do: "effect", effect: "cardforge.draw", params: { count: 1 } }] };
  const withShared = { ...snap, rules: { ...snap.rules, sharedAbilities: [study] } } as SetupSnapshot;

  it("shares an ability and links the card to it", async () => {
    const user = userEvent.setup();
    let value: Ability[] = [];
    mockRules.saveSharedAbility.mockImplementation(async (a: Ability) => ({ id: a.id, changed: [] }));
    render(<Harness initial={[{ ...study, id: "own", name: "" }]} onValue={(v) => (value = v)} />);
    await user.click(screen.getByRole("button", { name: "Share…" }));
    const dialog = within(screen.getByRole("dialog"));
    expect(dialog.getByRole("button", { name: "Share" })).toBeDisabled();
    await user.type(dialog.getByLabelText("Name (optional)"), "Study");
    await user.click(dialog.getByRole("button", { name: "Share" }));
    const saved = mockRules.saveSharedAbility.mock.calls[0][0] as Ability;
    expect(saved.name).toBe("Study");
    expect(saved.id).not.toBe("own");
    expect(value[0]).toMatchObject({ id: "own", link: saved.id, name: "Study" });
  });

  it("uses one, edits it everywhere and makes it separate again", async () => {
    const user = userEvent.setup();
    let value: Ability[] = [];
    mockRules.saveSharedAbility.mockImplementation(async (a: Ability) => {
      mockApi.getSetup.mockResolvedValue({ ...withShared, rules: { ...withShared.rules, sharedAbilities: [a] } });
      return { id: a.id, changed: [{ kind: "card", id: "c", name: "Other" }] };
    });
    render(<Harness initial={[]} setup={withShared} onValue={(v) => (value = v)} />);
    await user.click(screen.getByRole("button", { name: "Use a shared ability…" }));
    await user.click(screen.getByRole("button", { name: "Study" }));
    expect(value[0]).toMatchObject({ link: "s1", steps: study.steps });
    expect(screen.getByText("Shared")).toBeInTheDocument();
    expect(screen.queryByRole("group", { name: "Do" })).toBeNull();

    await user.click(screen.getByRole("button", { name: "Edit everywhere…" }));
    const dialog = within(screen.getByRole("dialog"));
    const cards = dialog.getByLabelText("Cards (optional)");
    fireEvent.change(cards, { target: { value: "3" } });
    await user.click(dialog.getByRole("button", { name: "Save everywhere" }));
    expect(value[0].steps).toEqual([{ do: "effect", effect: "cardforge.draw", params: { count: 3 } }]);
    expect(await screen.findByText(/you draw 3 cards/)).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Make it this card's own" }));
    expect(value[0].link).toBeUndefined();
    expect(screen.getByRole("group", { name: "Do" })).toBeInTheDocument();
  });

  it("treats a link this project does not have as an ordinary ability", async () => {
    const user = userEvent.setup();
    let value: Ability[] = [];
    render(<Harness initial={[{ ...study, id: "own", link: "elsewhere" }]} onValue={(v) => (value = v)} />);
    expect(screen.queryByText("Shared")).toBeNull();
    await user.click(screen.getByRole("button", { name: /Study/ }));
    await user.type(screen.getByLabelText("Name (optional)"), "!");
    expect(value[0]).toMatchObject({ name: "Study!" });
    expect(value[0].link).toBeUndefined();
  });

  it("lists them with what uses them, and stops sharing", async () => {
    const user = userEvent.setup();
    mockApi.getSetup.mockResolvedValue(withShared);
    mockRules.sharedAbilityUses.mockResolvedValue({ s1: [{ kind: "card", id: "c", name: "Scholar" }] });
    mockRules.deleteSharedAbility.mockResolvedValue({ id: "s1", changed: [{ kind: "card", id: "c", name: "Scholar" }] });
    render(<SharedAbilitiesSection />);
    await user.click(await screen.findByRole("button", { name: "Used by 1 card" }));
    expect(screen.getByText("Scholar")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Stop sharing" }));
    await user.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Stop sharing" }));
    expect(mockRules.deleteSharedAbility).toHaveBeenCalledWith("s1");
    expect(await screen.findByText(/1 item kept a separate copy/)).toBeInTheDocument();
  });
});
