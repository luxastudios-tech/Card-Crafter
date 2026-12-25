import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.fn();
let changed: () => void = () => undefined;
vi.mock("@tauri-apps/api/core", () => ({ invoke: (cmd: string, args?: unknown) => invoke(cmd, args), convertFileSrc: (x: string) => x }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: (name: string, f: () => void) => {
    if (name === "online-changed") changed = f;
    return Promise.resolve(() => undefined);
  },
}));

import { OnlineLobby } from "./online/OnlinePlay";
import { asBench, type OnlineState, type OnlineTable } from "./online/model";
import type { PlayerDeck } from "./player/api";

const deck = { id: "d1", name: "Fire", cards: [], secondaryId: "s1" } as unknown as PlayerDeck;
const table = (x: Partial<OnlineTable>): OnlineTable => ({ change: 1, phase: "lobby", seat: 1, terms: {}, players: ["Ann", "Ben"], away: [], ready: false, reconnecting: false, version: 0, toAct: 0, view: null, refused: null, refusals: 0, fair: null, unfairBecause: null, closed: null, ...x });
const info = (version: string) => ({ host: "Ann", game: { id: "g", name: "Realms", version, packageHash: "h" }, publisher: "Studio", terms: {}, fileSize: 2_500_000 });

let state: OnlineState;
let answers: Record<string, (args: never) => unknown>;
const set = async (x: Partial<OnlineState>) => {
  state = { ...state, ...x };
  await act(async () => changed());
};
const called = (cmd: string) => invoke.mock.calls.filter((c) => c[0] === cmd).map((c) => c[1]);

beforeEach(() => {
  localStorage.clear();
  invoke.mockReset();
  state = { code: null, onLan: false, looking: true, lobbies: [], number: 0, table: null };
  answers = { online_state: () => state, check_deck: () => ({ valid: true, problems: [] }), current_game: () => ({ game: { id: "g" } }) };
  invoke.mockImplementation((cmd: string, args: never) => Promise.resolve().then(() => answers[cmd]?.(args)));
});

describe("online lobby", () => {
  it("hosts with the picked deck and shows the invite code", async () => {
    const user = userEvent.setup();
    render(<OnlineLobby gameId="g" deck={deck} name="Ann" />);
    await user.click(await screen.findByRole("button", { name: "Open a lobby" }));
    expect(called("online_host")).toEqual([{ deckId: "d1", secondaryId: "s1", name: "Ann", onLan: true }]);
    await set({ code: "HB1-ABC", table: table({ seat: 0, players: ["Ann", null] }) });
    expect(await screen.findByLabelText("Your invite code")).toHaveValue("HB1-ABC");
    expect(screen.getByText("Waiting for a player…")).toBeInTheDocument();
  });

  it("joins a listed lobby and brings the deck", async () => {
    const user = userEvent.setup();
    answers.online_find = () => ({ info: info("1.0"), have: "same", installed: "1.0" });
    answers.online_join = () => void (state = { ...state, table: table({}) });
    state.lobbies = [{ code: "HB1-LAN", info: info("1.0") }];
    render(<OnlineLobby gameId="g" deck={deck} name="Ben" />);
    await set({});
    await user.click((await screen.findAllByRole("button", { name: "Join" }))[0]);
    await waitFor(() => expect(called("online_deck")).toEqual([{ deckId: "d1", secondaryId: "s1" }]));
    expect(called("online_join")).toEqual([{ code: "HB1-LAN", name: "Ben" }]);
  });

  it("asks for another deck when the host plays another format", async () => {
    const user = userEvent.setup();
    answers.online_find = () => ({ info: info("1.0"), have: "same", installed: "1.0" });
    answers.online_join = () => void (state = { ...state, table: table({ terms: { format: "mini" } }) });
    render(<OnlineLobby gameId="g" deck={deck} />);
    await set({});
    await user.type(await screen.findByLabelText("Invite code"), "HB1-X{Enter}");
    await waitFor(() => expect(called("online_join")).toHaveLength(1));
    await set({});
    expect(await screen.findByText("Pick a deck to begin.")).toBeInTheDocument();
    expect(called("online_deck")).toHaveLength(0);
  });

  it("says which versions differ, and shows the publisher before installing the host's", async () => {
    const user = userEvent.setup();
    const other = vi.fn();
    answers.online_find = () => ({ info: info("1.3"), have: "other", installed: "1.2" });
    answers.online_fetch = () => ({ path: "x", check: { manifest: { version: "1.3", publisher: { name: "Studio" } }, fingerprint: "ab-cd", packageHash: "h", action: { action: "update", from: "1.2" } } });
    answers.online_install = () => "g";
    answers.current_game = () => null;
    render(<OnlineLobby gameId="g" deck={deck} onOtherGame={other} />);
    await set({});
    await user.type(await screen.findByLabelText("Invite code"), "HB1-X{Enter}");
    expect(await screen.findByText(/You have version 1.2/)).toBeInTheDocument();
    expect(called("online_join")).toHaveLength(0);
    await user.click(screen.getByRole("button", { name: "Get it from Ann (2.5 MB)" }));
    expect(await screen.findByText("Studio")).toBeInTheDocument();
    expect(called("online_install")).toHaveLength(0);
    await user.click(screen.getByRole("button", { name: "Update to 1.3" }));
    await waitFor(() => expect(other).toHaveBeenCalledWith("g", "HB1-X"));
  });

  it("never offers another game's file in a Player made for one game", async () => {
    const user = userEvent.setup();
    answers.online_find = () => ({ info: info("1.3"), have: "other", installed: "1.2" });
    render(<OnlineLobby gameId="g" deck={deck} />);
    await set({});
    await user.type(await screen.findByLabelText("Invite code"), "HB1-X{Enter}");
    await screen.findByText(/You have version 1.2/);
    expect(screen.queryByRole("button", { name: /Get it/ })).toBeNull();
  });

  it("says why the host turned the player away", async () => {
    state.table = table({ phase: "closed", closed: { reason: "full", message: "this match is full" } });
    render(<OnlineLobby gameId="g" deck={deck} />);
    await set({});
    expect(await screen.findByText("This match is full.")).toBeInTheDocument();
  });

  it("gives the table no seed and no decks", () => {
    const b = asBench(table({ view: { version: 3 } as never, version: 3, refused: "no" }));
    expect(b).toMatchObject({ seed: 0, decks: [], commands: 3, error: "no" });
  });
});
