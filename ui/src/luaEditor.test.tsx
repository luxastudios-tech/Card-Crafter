import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { MatchCardView, MatchView } from "./api/types";
import { demoSnapshot } from "./test/demoSnapshot";

const rules = vi.hoisted(() => ({ effectStarters: vi.fn(), openEffect: vi.fn(), readEarlierEffect: vi.fn(), checkEffect: vi.fn(), saveEffect: vi.fn(), tryEffect: vi.fn() }));
vi.mock("./effects/rulesApi", () => ({ rulesApi: rules }));

import { BoardDiff, cardChanges } from "./effects/BoardDiff";
import { luaPieces, shiftLines } from "./effects/CodeEditor";
import { changed, idFor, keepWork, keptWork, LuaEditor, startWork, type Work } from "./effects/LuaEditor";
import type { EffectDetails, EffectDraft, ScriptTrial } from "./effects/rulesApi";

const snap = demoSnapshot();
const details: EffectDetails = { id: "me.zap", name: "Zap", version: "1.0.0", entry: "main.lua", kind: "action", permissions: ["game.read"], parameters: [{ key: "amount", type: "integer", label: "Damage", default: 2 }] };
const draft = (extra: Partial<EffectDraft> = {}): EffectDraft => ({ folder: "/fx/me.zap", place: "custom", manifest: details, code: "return {}", stamp: "s1", mine: true, earlier: [], problems: [], ...extra });
const opened = (d: EffectDraft): Work => ({ draft: d, manifest: d.manifest, code: d.code, inProject: false });

const card = (instance: number, extra: Partial<MatchCardView> = {}): MatchCardView =>
  ({ instance, cardId: "c", name: `Card ${instance}`, cardTypeId: "t", owner: 0, controller: 0, values: { health: 5 }, changed: [], keywords: [], counters: {}, attachedTo: null, token: false, activated: [], tapped: false, faceDown: false, hidden: false, ...extra }) as MatchCardView;
const board = (play: MatchCardView[], hand: MatchCardView[] = [], life = 20): MatchView =>
  ({
    players: [{ index: 0, resources: [{ id: "life", name: "Life", value: life }], pools: [] }],
    zones: [
      { zone: "play", name: "Play", role: "play", owner: 0, visibility: "public", count: play.length, cards: play },
      { zone: "hand", name: "Hand", role: "hand", owner: 0, visibility: "owner", count: hand.length, cards: hand },
    ],
  }) as unknown as MatchView;
const trial = (extra: Partial<ScriptTrial> = {}): ScriptTrial => ({ before: board([card(1)]), after: board([card(1)]), logs: [], requests: [], happened: [], instructions: 1000, instructionLimit: 1000000, ...extra });

const show = (work: Work, props: Partial<Parameters<typeof LuaEditor>[0]> = {}) => render(<LuaEditor projectId="p" start={work} snap={snap} taken={["me.zap"]} onClose={vi.fn()} onSaved={vi.fn()} {...props} />);
const code = () => screen.getByLabelText<HTMLTextAreaElement>("Lua code");

beforeEach(() => {
  vi.resetAllMocks();
  rules.checkEffect.mockResolvedValue([]);
  localStorage.clear();
  keepWork("p", null);
});

describe("coloring Lua", () => {
  it("never loses a character", () => {
    const text = 'local x = "a\\"b" -- note\n--[[ long\nnote ]] x = [==[ raw ]] ]==] + 0xFF\nif cardforge.log then return 1.5e3 end \'open';
    const pieces = luaPieces(text);
    expect(pieces.map((p) => p.text).join("")).toBe(text);
    const kind = (t: string) => pieces.find((p) => p.text === t)?.kind;
    expect(kind("local")).toBe("keyword");
    expect(kind('"a\\"b"')).toBe("string");
    expect(kind("--[[ long\nnote ]]")).toBe("comment");
    expect(kind("[==[ raw ]] ]==]")).toBe("string");
    expect(kind("cardforge.log")).toBe("api");
    expect(kind("0xFF")).toBe("number");
    expect(kind("1.5e3")).toBe("number");
    expect(kind("'open")).toBe("string");
  });
  it("indents and takes back the lines a selection touches", () => {
    expect(shiftLines("a\nb\nc", 0, 3, false)).toEqual({ text: "  a\n  b\nc", from: 2, to: 7 });
    expect(shiftLines("a\nb\nc", 0, 2, false).text).toBe("  a\nb\nc");
    expect(shiftLines("  a\n b", 3, 6, true)).toEqual({ text: "a\nb", from: 1, to: 3 });
  });
});

describe("new effects", () => {
  it("get an id of their own", () => {
    expect(idFor("Pixel Co", "Big Bang!")).toBe("pixel-co.big-bang");
    const w = startWork({ ...details, replaces: ["me.old"] }, "x", ["me.zap", "me.zap-2"]);
    expect(w.manifest.id).toBe("me.zap-3");
    expect(w.manifest.replaces).toBeUndefined();
    expect(changed(w)).toBe(true);
  });
  it("follow their name until the id is changed by hand, and are saved where chosen", async () => {
    const user = userEvent.setup();
    rules.saveEffect.mockImplementation(async (e) => draft({ manifest: e.manifest, code: e.code, stamp: "s2" }));
    const onSaved = vi.fn();
    show(startWork(details, "return 1", []), { onSaved });
    const name = screen.getByLabelText("Name", { selector: ".lua-details > label input" });
    await user.clear(name);
    await user.type(name, "Fire Ball");
    expect(screen.getByLabelText(/^Id/)).toHaveValue("me.fire-ball");
    await user.clear(screen.getByLabelText(/^Id/));
    await user.type(screen.getByLabelText(/^Id/), "ana.boom");
    await user.type(name, "s");
    expect(screen.getByLabelText(/^Id/)).toHaveValue("ana.boom");
    await user.selectOptions(screen.getByLabelText("Save it"), "project");
    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(onSaved).toHaveBeenCalled());
    expect(rules.saveEffect).toHaveBeenCalledWith(expect.objectContaining({ inProject: true, unfinished: false, manifest: expect.objectContaining({ id: "ana.boom", name: "Fire Balls" }) }));
    expect(screen.getByLabelText(/^Id/)).toBeDisabled();
    expect(screen.getByRole("button", { name: "Save" })).toBeDisabled();
    expect(startWork(details, "", []).manifest.id).toBe("ana.zap");
  });
});

describe("the Lua editor", () => {
  it("shows problems with their line and asks before saving broken code", async () => {
    const user = userEvent.setup();
    rules.checkEffect.mockResolvedValue([{ message: "unexpected symbol", line: 2 }]);
    rules.saveEffect.mockImplementation(async (e) => draft({ code: e.code, stamp: "s2" }));
    show(opened(draft()));
    fireEvent.change(code(), { target: { value: "a\nb =\nc" } });
    await user.click(await screen.findByRole("button", { name: "Line 2" }));
    expect(code().value.slice(code().selectionStart, code().selectionEnd)).toBe("b =");
    await user.click(screen.getByRole("button", { name: "Save" }));
    const ask = await screen.findByRole("dialog");
    expect(rules.saveEffect).not.toHaveBeenCalled();
    await user.click(within(ask).getByRole("button", { name: "Save anyway" }));
    await waitFor(() => expect(rules.saveEffect).toHaveBeenCalledWith(expect.objectContaining({ folder: "/fx/me.zap", stamp: "s1", unfinished: true })));
  });

  it("keeps unsaved work for later, and asks before dropping it", async () => {
    const user = userEvent.setup();
    const onClose = vi.fn();
    const { unmount } = show(opened(draft()), { onClose });
    expect(keptWork("p")).toBeNull();
    fireEvent.change(code(), { target: { value: "new" } });
    unmount();
    expect(keptWork("p")?.code).toBe("new");
    expect(keptWork("other")).toBeNull();
    show(keptWork("p")!, { onClose });
    expect(code()).toHaveValue("new");
    await user.click(screen.getByRole("button", { name: "Back to effects" }));
    expect(onClose).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Leave without saving" }));
    expect(onClose).toHaveBeenCalled();
    expect(keptWork("p")).toBeNull();
  });

  it("opens other people's effects for reading, and changes them only on purpose", async () => {
    const user = userEvent.setup();
    rules.saveEffect.mockResolvedValue(draft());
    show(opened(draft({ mine: false })));
    expect(code()).toHaveAttribute("readonly");
    expect(screen.getByRole("button", { name: "Save" })).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "change the original" }));
    await user.click(screen.getByRole("button", { name: "Change the original" }));
    fireEvent.change(code(), { target: { value: "mine now" } });
    await user.click(screen.getByRole("button", { name: "Save" }));
    await waitFor(() => expect(rules.saveEffect).toHaveBeenCalledWith(expect.objectContaining({ takeOver: true, code: "mine now" })));
  });

  it("makes a copy with its own id", async () => {
    const user = userEvent.setup();
    show(opened(draft({ mine: false, place: "official" })));
    expect(screen.queryByRole("button", { name: "change the original" })).toBeNull();
    await user.click(screen.getByRole("button", { name: "Make a copy to change" }));
    expect(screen.getByLabelText(/^Id/)).toHaveValue("me.zap-copy");
    expect(code()).not.toHaveAttribute("readonly");
  });

  it("brings back an earlier version without saving", async () => {
    const user = userEvent.setup();
    rules.readEarlierEffect.mockResolvedValue([{ ...details, version: "0.9.0" }, "old code"]);
    show(opened(draft({ earlier: [{ id: "b1", version: "0.9.0", savedAt: "2026-12-01T10:00:00Z" }] })));
    await user.selectOptions(screen.getByLabelText("Earlier versions"), "b1");
    await waitFor(() => expect(code()).toHaveValue("old code"));
    expect(screen.getByLabelText("Version")).toHaveValue("0.9.0");
    expect(rules.saveEffect).not.toHaveBeenCalled();
  });

  it("runs unsaved code with the chosen settings and shows what changed", async () => {
    const user = userEvent.setup();
    rules.tryEffect.mockResolvedValue(trial({ logs: ["dealt 2"], requests: [{ effect: "cardforge.damage", params: { amount: 2 }, targets: ["Card 1"] }], happened: ["Card 1 lost 2"], after: board([card(1, { values: { health: 3 } })], [], 18) }));
    show(opened(draft()));
    fireEvent.change(code(), { target: { value: "try me" } });
    const panel = within(screen.getByRole("region", { name: "Test run" }));
    await user.selectOptions(panel.getByLabelText("Use it on"), "yourCard");
    fireEvent.keyDown(code(), { key: "Enter", ctrlKey: true });
    expect(await panel.findByText("It ran without errors.")).toBeInTheDocument();
    expect(rules.tryEffect).toHaveBeenCalledWith(details, "try me", { params: { amount: 2 }, target: "yourCard", seed: 1, times: 1 });
    expect(panel.getByText("dealt 2")).toBeInTheDocument();
    expect(panel.getByText("damage")).toBeInTheDocument();
    const after = within(panel.getByRole("region", { name: "After" }));
    expect(after.getByText("Life 18")).toHaveClass("changed");
    expect(after.getByText(/5 → 3/)).toBeInTheDocument();

    rules.tryEffect.mockResolvedValue(trial({ error: { message: "attempt to index nil", line: 1 }, logs: ["before it broke"] }));
    await user.click(panel.getByRole("button", { name: "Run it" }));
    expect(await panel.findByText(/stopped on line 1/)).toBeInTheDocument();
    expect(panel.getByText("before it broke")).toBeInTheDocument();
    expect(panel.queryByRole("region", { name: "After" })).toBeNull();
  });

  it("indents new lines and puts a reference in at the cursor", async () => {
    const user = userEvent.setup();
    show(opened(draft({ code: "if x then" })));
    code().setSelectionRange(9, 9);
    fireEvent.keyDown(code(), { key: "Enter" });
    expect(code()).toHaveValue("if x then\n  ");
    await user.click(screen.getByRole("button", { name: "cardforge.random(1, 6)" }));
    expect(code()).toHaveValue("if x then\n  cardforge.random(1, 6)");
    act(() => code().focus());
    fireEvent.keyDown(code(), { key: "Tab", shiftKey: true });
    expect(code()).toHaveValue("if x then\ncardforge.random(1, 6)");
  });
});

describe("before and after", () => {
  it("names moves, numbers, counters and keywords", () => {
    const at = (c: MatchCardView, zone: string) => ({ card: c, zone, zoneName: zone });
    expect(cardChanges(at(card(1), "Hand"), at(card(1, { values: { health: 7 }, counters: { charge: 2 }, keywords: [{ id: "k", name: "Fast" }] as never, tapped: true }), "Play"), { health: "Health" })).toEqual(["from Hand", "Health 5 → 7", "charge counters 0 → 2", "gains Fast", "tapped"]);
    expect(cardChanges(undefined, at(card(1), "Play"), {})).toEqual(["new"]);
    expect(cardChanges(at(card(1), "Play"), at(card(1), "Play"), {})).toEqual([]);
  });
  it("marks only what changed", () => {
    render(<BoardDiff before={board([card(1), card(2)])} after={board([card(1)], [card(2)])} names={{}} />);
    const after = within(screen.getByRole("region", { name: "After" }));
    expect(after.getByText("Card 1").closest("li")).not.toHaveClass("changed");
    expect(after.getByText("Card 2").closest("li")).toHaveClass("changed");
    expect(after.getByText("from Play")).toBeInTheDocument();
  });
});
