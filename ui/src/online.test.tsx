import type { ReactNode } from "react";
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
import { OnlineMatch } from "./online/OnlineMatch";
import type { PlayerDeck } from "./player/api";

vi.mock("./routes/GameTable", () => ({
  PlayTable: ({ online, onLeave }: { online: { note: ReactNode }; onLeave: () => void }) => (
    <div>
      {online.note}
      <button onClick={onLeave}>Leave the match</button>
    </div>
  ),
}));

const deck = { id: "d1", name: "Fire", cards: [], secondaryId: "s1" } as unknown as PlayerDeck;
const table = (x: Partial<OnlineTable>): OnlineTable => ({ change: 1, phase: "lobby", seat: 1, terms: {}, players: ["Ann", "Ben"], faces: [], away: [], claimIn: null, timeLeft: [], timeRuns: [], endedBy: null, ready: false, reconnecting: false, version: 0, toAct: 0, view: null, refused: null, refusals: 0, fair: null, unfairBecause: null, closed: null, ...x });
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
  state = { code: null, reach: null, onLan: false, looking: true, lobbies: [], number: 0, table: null };
  answers = { online_state: () => state, check_deck: () => ({ valid: true, problems: [] }), current_game: () => ({ game: { id: "g" } }) };
  invoke.mockImplementation((cmd: string, args: never) => Promise.resolve().then(() => answers[cmd]?.(args)));
});

describe("online lobby", () => {
  it("hosts with the picked deck and shows the invite code", async () => {
    const user = userEvent.setup();
    render(<OnlineLobby gameId="g" deck={deck} name="Ann" />);
    await user.click(await screen.findByRole("button", { name: "Open a lobby" }));
    expect(called("online_host")).toEqual([{ deckId: "d1", secondaryId: "s1", lobby: { name: "Ann", onLan: true, timeLimit: null, wait: 180 } }]);
    await set({ code: "HB2-ABC", table: table({ seat: 0, players: ["Ann", null] }) });
    expect(await screen.findByLabelText("Your invite code")).toHaveValue("HB2-ABC");
    expect(screen.getByText("Waiting for a player…")).toBeInTheDocument();
  });

  it("checks the paired deck too", async () => {
    answers.check_deck = ({ id }: { id: string }) => ({ valid: id !== "s1", problems: [] });
    render(<OnlineLobby gameId="g" deck={deck} name="Ann" />);
    expect(await screen.findByText(/The deck paired with “Fire” does not follow the deck rules yet/)).toBeInTheDocument();
  });

  it("joins a listed lobby and brings the deck", async () => {
    const user = userEvent.setup();
    answers.online_find = () => ({ info: info("1.0"), have: "same", installed: "1.0" });
    answers.online_join = () => void (state = { ...state, table: table({}) });
    state.lobbies = [{ code: "HB2-LAN", info: info("1.0") }];
    render(<OnlineLobby gameId="g" deck={deck} name="Ben" />);
    await set({});
    await user.click((await screen.findAllByRole("button", { name: "Join" }))[0]);
    await waitFor(() => expect(called("online_deck")).toEqual([{ deckId: "d1", secondaryId: "s1" }]));
    expect(called("online_join")).toEqual([{ code: "HB2-LAN", name: "Ben" }]);
  });

  it("shows the other player's picture and outline in the lobby", async () => {
    const looks = [{ id: "ring", name: "Ring", kind: "outline", color: "#ffcc00" }];
    answers.get_setup = () => ({ rules: { progression: { looks } } });
    answers.list_cards = () => [];
    state = { ...state, table: table({ faces: [{ avatarAssetId: "hero", outlineId: "ring" }, {}] }) };
    render(<OnlineLobby gameId="g" deck={deck} />);
    await set({});
    const face = await screen.findByRole("img", { name: "Ann's picture" });
    expect(face.querySelector("img")).toHaveAttribute("src", expect.stringContaining("hero"));
    expect(face.querySelector(".outline-art")).not.toBeNull();
    // Ben sits here; their own picture is no news to them.
    expect(screen.queryByRole("img", { name: "Ben's picture" })).toBeNull();
  });

  it("asks for another deck when the host plays another format", async () => {
    const user = userEvent.setup();
    answers.online_find = () => ({ info: info("1.0"), have: "same", installed: "1.0" });
    answers.online_join = () => void (state = { ...state, table: table({ terms: { format: "mini" } }) });
    render(<OnlineLobby gameId="g" deck={deck} />);
    await set({});
    await user.type(await screen.findByLabelText("Invite code"), "HB2-X{Enter}");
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
    await user.type(await screen.findByLabelText("Invite code"), "HB2-X{Enter}");
    expect(await screen.findByText(/You have version 1.2/)).toBeInTheDocument();
    expect(called("online_join")).toHaveLength(0);
    await user.click(screen.getByRole("button", { name: "Get it from Ann (2.5 MB)" }));
    expect(await screen.findByText("Studio")).toBeInTheDocument();
    expect(called("online_install")).toHaveLength(0);
    await user.click(screen.getByRole("button", { name: "Update to 1.3" }));
    await waitFor(() => expect(other).toHaveBeenCalledWith("g", "HB2-X"));
  });

  it("never offers another game's file in a Player made for one game", async () => {
    const user = userEvent.setup();
    answers.online_find = () => ({ info: info("1.3"), have: "other", installed: "1.2" });
    render(<OnlineLobby gameId="g" deck={deck} />);
    await set({});
    await user.type(await screen.findByLabelText("Invite code"), "HB2-X{Enter}");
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

  it("waits for the relay before it shows a code, and says when there is none", async () => {
    state = { ...state, code: "HB2-HOME", reach: "connecting", table: table({ seat: 0, players: ["Ann", null] }) };
    render(<OnlineLobby gameId="g" deck={deck} />);
    await set({});
    expect(await screen.findByText(/works over the internet/)).toBeInTheDocument();
    expect(screen.queryByLabelText("Your invite code")).toBeNull();
    expect(screen.getByRole("button", { name: "Copy the code" })).toBeDisabled();
    await set({ reach: "noRelay" });
    expect(screen.getByText(/only works on your own network for now/)).toBeInTheDocument();
    expect(screen.getByLabelText("Your invite code")).toHaveValue("HB2-HOME");
    await set({ reach: "internet", code: "HB2-WORLD" });
    expect(screen.queryByText(/for now/)).toBeNull();
    expect(screen.getByLabelText("Your invite code")).toHaveValue("HB2-WORLD");
  });

  it("hosts with a time limit and shows it to whoever joins", async () => {
    const user = userEvent.setup();
    render(<OnlineLobby gameId="g" deck={deck} name="Ann" />);
    await user.click(await screen.findByText("No time limit, 3 minutes to come back"));
    await user.selectOptions(screen.getByLabelText("Time to think"), "90 seconds a turn, 30 seconds to answer");
    await user.selectOptions(screen.getByLabelText(/may claim the win after/), "10 minutes");
    await user.click(screen.getByRole("button", { name: "Open a lobby" }));
    const timeLimit = { kind: "turn", turn: 90, response: 30 } as const;
    expect(called("online_host")).toMatchObject([{ lobby: { timeLimit, wait: 600 } }]);
    await set({ table: table({ terms: { timeLimit, wait: 600 } }) });
    expect(await screen.findByText("90 seconds a turn, 30 seconds to answer. Whoever drops out has 10 minutes to come back.")).toBeInTheDocument();
  });

  it("changes or turns off the relay, and says why an address is refused", async () => {
    const user = userEvent.setup();
    answers.online_relay = () => ({ kind: "public" });
    answers.online_set_relay = ({ relay }: { relay: { kind: string; url?: string } }) => {
      if (relay.kind === "own" && !relay.url!.startsWith("http")) throw new Error("that is not a relay's address");
      return relay;
    };
    render(<OnlineLobby gameId="g" deck={deck} />);
    await user.click(await screen.findByText("Playing over the internet: on"));
    const pick = screen.getByLabelText("How players on other networks reach you");
    await user.selectOptions(pick, "off");
    expect(called("online_set_relay")).toEqual([{ relay: { kind: "off" } }]);
    expect(screen.getByText("No server on the internet is contacted.")).toBeInTheDocument();
    await user.selectOptions(pick, "own");
    expect(called("online_set_relay")).toHaveLength(1);
    await user.type(screen.getByLabelText("Its address"), "nonsense");
    await user.tab();
    expect(await screen.findByText(/not a relay's address/)).toBeInTheDocument();
  });

  const saved = { hosting: false, opponent: "Ann", version: "1.0", began: 1_766_000_000 };

  it("offers to go on with an unfinished match before anything new", async () => {
    const user = userEvent.setup();
    answers.online_saved = () => saved;
    answers.online_resume = ({ code }: { code: string | null }) => {
      if (!code) throw new Error("the host can't be reached");
    };
    render(<OnlineLobby gameId="g" deck={deck} />);
    await user.click(await screen.findByRole("button", { name: "Go on" }));
    expect(screen.queryByRole("button", { name: "Open a lobby" })).toBeNull();
    expect(await screen.findByText(/can't be reached/)).toBeInTheDocument();
    await user.type(screen.getByLabelText("New invite code"), "HB2-NEW");
    await user.click(screen.getByRole("button", { name: "Go on" }));
    await waitFor(() => expect(called("online_resume")).toEqual([{ code: null }, { code: "HB2-NEW" }]));
  });

  it("gives an unfinished match up only when asked twice", async () => {
    const user = userEvent.setup();
    let kept: typeof saved | null = saved;
    answers.online_saved = () => kept;
    answers.online_forget = () => void (kept = null);
    render(<OnlineLobby gameId="g" deck={deck} />);
    await user.click(await screen.findByRole("button", { name: "Give it up" }));
    expect(called("online_forget")).toHaveLength(0);
    await user.click(screen.getByRole("button", { name: "Yes, give it up" }));
    expect(await screen.findByRole("button", { name: "Open a lobby" })).toBeInTheDocument();
  });
});

describe("online match", () => {
  const view = (x = {}) => ({ version: 3, status: { type: "playing" }, ...x }) as never;
  const match = (x: Partial<OnlineTable>, code: string | null = null) =>
    render(<OnlineMatch projectId="p" online={{ ...state, code, table: table({ phase: "playing", view: view(), ...x }) }} onLeave={() => undefined} />);

  it("counts the time down for whoever has to act", () => {
    vi.useFakeTimers();
    try {
      match({ timeLeft: [65_000, 30_000], timeRuns: [0] });
      const clocks = () => screen.getByRole("group", { name: "Time left" }).textContent;
      expect(clocks()).toBe("Ann 1:05You 0:30");
      act(() => void vi.advanceTimersByTime(6000));
      expect(clocks()).toBe("Ann 0:59You 0:30");
    } finally {
      vi.useRealTimers();
    }
  });

  it("lets the win be claimed only after the wait", async () => {
    const user = userEvent.setup();
    const { unmount } = match({ seat: 0, away: [1], claimIn: 120_000 });
    expect(screen.getByText(/claim the win in 2:00/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Claim the win" })).toBeNull();
    unmount();
    match({ seat: 0, away: [1], claimIn: 0 });
    await user.click(screen.getByRole("button", { name: "Claim the win" }));
    expect(called("online_claim")).toHaveLength(1);
  });

  it("says who was gone or out of time, and that a stopped match is saved", () => {
    const over = (winner: number) => view({ status: { type: "finished", winners: [winner], reason: "x" } });
    match({ phase: "finished", endedBy: "away", view: over(0), terms: { wait: 60 } });
    expect(screen.getByText("You were gone for longer than 1 minute, and Ann claimed the win.")).toBeInTheDocument();
    match({ phase: "finished", endedBy: "time", view: over(1) });
    expect(screen.getByText("Ann's time ran out.")).toBeInTheDocument();
    match({ phase: "closed", closed: { reason: "paused", message: "the host left" } });
    expect(screen.getByText(/The match stopped: the host left. To go on later/)).toBeInTheDocument();
  });

  it("explains leaving differently to the host", async () => {
    const user = userEvent.setup();
    match({ seat: 0 }, "HB2-X");
    await user.click(screen.getByRole("button", { name: "Leave the match" }));
    expect(screen.getByText(/It runs on your computer/)).toBeInTheDocument();
  });
});
