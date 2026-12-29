// Live updates as players of an installed game see them.
import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { LiveView } from "./updates/types";

const mockPlayer = vi.hoisted(() => ({ live: vi.fn(), liveAllow: vi.fn(), liveCheck: vi.fn(), liveUpdate: vi.fn(), liveNewsRead: vi.fn() }));
vi.mock("./player/api", () => ({ playerApi: mockPlayer }));
import { LiveGate, LivePanel, liveChanged } from "./player/LiveUpdates";

const game = { id: "me.g", name: "Five Realms", version: "1.0.0", liveAddress: "https://g.pages.dev/" };
const view = (over: Partial<LiveView> = {}): LiveView => ({
  host: "g.pages.dev",
  allowed: true,
  checkedAt: null,
  update: null,
  news: [],
  checks: { atStart: true, again: true, newestOnly: false },
  ...over,
});
const update = { version: "1.1.0", notes: "More cards", size: 1000, needsNewerPlayer: false, unfinishedMatch: false };
const onUpdated = vi.fn();
const onChanged = vi.fn();
const gate = (g: Partial<typeof game> = {}, shown = 0) =>
  render(
    <LiveGate shown={shown} game={{ ...game, ...g }} onUpdated={onUpdated} onChanged={onChanged}>
      <p>The game</p>
    </LiveGate>,
  );

beforeEach(() => {
  [...Object.values(mockPlayer), onUpdated, onChanged].forEach((f) => f.mockReset());
  mockPlayer.live.mockResolvedValue(view());
  mockPlayer.liveCheck.mockResolvedValue(view());
  mockPlayer.liveNewsRead.mockResolvedValue(undefined);
});

describe("live updates in the Player", () => {
  it("leaves a game without an address alone", () => {
    gate({ liveAddress: undefined });
    expect(screen.getByText("The game")).toBeInTheDocument();
    expect(mockPlayer.live).not.toHaveBeenCalled();
  });

  it("asks before the first look, and a no is kept", async () => {
    const user = userEvent.setup();
    mockPlayer.live.mockResolvedValue(view({ allowed: null }));
    mockPlayer.liveAllow.mockResolvedValue(view({ allowed: false }));
    gate();
    expect(await screen.findByText("g.pages.dev")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "No, stay offline" }));
    expect(await screen.findByText("The game")).toBeInTheDocument();
    expect(mockPlayer.liveAllow).toHaveBeenCalledWith("me.g", false);
    expect(mockPlayer.liveCheck).not.toHaveBeenCalled();
  });

  it("connects before the game shows, and offers the new version", async () => {
    const user = userEvent.setup();
    let answer!: (v: LiveView) => void;
    mockPlayer.liveCheck.mockReturnValue(new Promise((r) => (answer = r)));
    gate();
    expect(await screen.findByText("Connecting to server…")).toBeInTheDocument();
    expect(screen.queryByText("The game")).not.toBeInTheDocument();
    await act(async () => answer(view({ update })));
    expect(screen.getByText("More cards")).toBeInTheDocument();
    mockPlayer.liveUpdate.mockRejectedValueOnce(new Error("the web address does not answer"));
    await user.click(screen.getByRole("button", { name: /Update now/ }));
    expect(await screen.findByText(/was not installed: the web address does not answer/)).toBeInTheDocument();
    mockPlayer.liveUpdate.mockResolvedValue({});
    await user.click(screen.getByRole("button", { name: /Update now/ }));
    await waitFor(() => expect(onUpdated).toHaveBeenCalled());
  });

  it("keeps the loading screen up long enough to be read", async () => {
    gate({}, 300);
    expect(await screen.findByText("Connecting to server…")).toBeInTheDocument();
    await waitFor(() => expect(mockPlayer.liveCheck).toHaveBeenCalled());
    expect(screen.queryByText("The game")).not.toBeInTheDocument();
    expect(await screen.findByText("The game")).toBeInTheDocument();
  });

  it("opens the game when nothing answers, and says so", async () => {
    mockPlayer.liveCheck.mockRejectedValue(new Error("the web address does not answer"));
    gate();
    expect(await screen.findByText("The game")).toBeInTheDocument();
    expect(screen.getByText(/server did not answer. You can play as usual/)).toBeInTheDocument();
  });

  it("does not hold up a player who won't wait", async () => {
    const user = userEvent.setup();
    let answer!: (v: LiveView) => void;
    mockPlayer.liveCheck.mockReturnValue(new Promise((r) => (answer = r)));
    gate();
    await user.click(await screen.findByRole("button", { name: "Play without connecting" }));
    await act(async () => answer(view({ update })));
    expect(screen.getByText("The game")).toBeInTheDocument();
  });

  it("looks in the background when the creator wants no waiting", async () => {
    mockPlayer.live.mockResolvedValue(view({ checks: { atStart: false, again: false, newestOnly: false } }));
    mockPlayer.liveCheck.mockReturnValue(new Promise(() => undefined));
    gate();
    expect(await screen.findByText("The game")).toBeInTheDocument();
    expect(mockPlayer.liveCheck).toHaveBeenCalledWith("me.g", false);
  });

  it("offers to show what was switched while the game was open", async () => {
    const user = userEvent.setup();
    mockPlayer.live.mockResolvedValue(view({ checks: { atStart: false, again: false, newestOnly: false } }));
    mockPlayer.liveCheck.mockResolvedValue(view({ switched: true }));
    gate();
    expect(await screen.findByText(/things for sale have changed/)).toBeInTheDocument();
    expect(onChanged).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Show the changes" }));
    expect(onChanged).toHaveBeenCalledTimes(1);
    expect(screen.queryByText(/things for sale have changed/)).not.toBeInTheDocument();
  });

  it("shows news once and passes on what the creator switched", async () => {
    const user = userEvent.setup();
    mockPlayer.liveCheck.mockResolvedValue(view({ news: [{ id: "n", at: "2026-12-28T00:00:00Z", title: "Winter is here", unread: true }] }));
    gate();
    expect(await screen.findByText("Winter is here")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Close" }));
    expect(mockPlayer.liveNewsRead).toHaveBeenCalledWith("me.g");
    expect(screen.queryByText("Winter is here")).not.toBeInTheDocument();
    act(() => liveChanged());
    expect(onChanged).toHaveBeenCalled();
  });

  it("can be switched off and asked by hand in the settings", async () => {
    const user = userEvent.setup();
    render(<LivePanel game={game} onUpdated={onUpdated} />);
    await user.click(await screen.findByRole("button", { name: "Check now" }));
    expect(mockPlayer.liveCheck).toHaveBeenCalledWith("me.g", true);
    expect(await screen.findByText("You have the newest version.")).toBeInTheDocument();
    mockPlayer.liveCheck.mockResolvedValue(view({ update: { ...update, needsNewerPlayer: true } }));
    await user.click(screen.getByRole("button", { name: "Check now" }));
    expect(await screen.findByText(/needs a newer Homebrew Player/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Update now/ })).not.toBeInTheDocument();
    mockPlayer.liveAllow.mockResolvedValue(view({ allowed: false }));
    await user.click(screen.getByRole("checkbox"));
    expect(mockPlayer.liveAllow).toHaveBeenCalledWith("me.g", false);
  });
});
