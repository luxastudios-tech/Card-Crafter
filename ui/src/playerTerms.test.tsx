// Terms in Homebrew Player, and the page where creators write theirs.
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router-dom";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { TermsView } from "./api/types";

const mockPlayer = vi.hoisted(() => ({ info: vi.fn(), terms: vi.fn(), agreeToTerms: vi.fn(), games: vi.fn(), current: vi.fn(), open: vi.fn(), close: vi.fn(), quit: vi.fn(), cover: vi.fn(), checkFile: vi.fn(), install: vi.fn(), changes: vi.fn() }));
vi.mock("./player/api", () => ({ playerApi: mockPlayer, pickGameFile: vi.fn() }));
const mockApi = vi.hoisted(() => ({ getSetup: vi.fn(), listAssets: vi.fn(), listCards: vi.fn(), playerTerms: vi.fn(), savePlayerTerms: vi.fn(), samplePlayerTerms: vi.fn(), publishDefaults: vi.fn() }));
vi.mock("./api/client", async (orig) => ({ ...(await orig<typeof import("./api/client")>()), api: mockApi }));
vi.mock("./routes/GameTable", () => ({ PlayTable: ({ header }: { header: React.ReactNode }) => <div>{header}The table</div> }));
const app = vi.hoisted(() => ({ project: { readOnly: false } }));
vi.mock("./state/AppContext", () => ({ useApp: () => app }));
vi.mock("./studio/unsaved", () => ({ useUnsaved: () => {} }));

import { PlayerApp } from "./player/PlayerApp";
import { PlayerTerms } from "./routes/PlayerTerms";

const view = (over: Partial<TermsView> = {}): TermsView => ({ title: "Homebrew Player Terms of Use", version: "1", text: "TITLE\n\n1. Who can agree\n\nEveryone.", textSha256: "ours", statements: ["I agree to be bound."], agreement: null, recordChanged: false, ...over });
const done = { version: "1", textSha256: "x", agreedAt: "2026-12-28T00:00:00Z", appVersion: "0.1.0" };
const theirs = (over: Partial<TermsView> = {}) => view({ title: "Terms of Five Realms", text: "Be kind.\nAlways.", textSha256: "theirs", statements: ["I agree with Test Studio."], publisherKey: "key", ...over });
const game = { id: "me.g", name: "Five Realms", publisher: "Test Studio", version: "1.0.0", description: "", fingerprint: "ab", deckMode: "premade", cover: null };

/** What was agreed to, as the Player remembers it. */
let ours = false;
let game_ = false;
beforeEach(() => {
  ours = false;
  game_ = false;
  Object.values(mockPlayer).forEach((f) => f.mockReset().mockResolvedValue(undefined));
  Object.values(mockApi).forEach((f) => f.mockReset().mockResolvedValue([]));
  mockApi.getSetup.mockResolvedValue({ rules: {}, scenarios: [], elements: [] });
  mockPlayer.info.mockResolvedValue({ version: "0.1.0", bundledGame: null });
  mockPlayer.current.mockResolvedValue(null);
  mockPlayer.games.mockResolvedValue([game]);
  mockPlayer.cover.mockResolvedValue(null);
  mockPlayer.open.mockResolvedValue({ game, summary: { id: "p", name: "Five Realms" } });
  mockPlayer.terms.mockImplementation(async (id?: string) => (id ? theirs({ agreement: game_ ? done : null }) : view({ agreement: ours ? done : null })));
  mockPlayer.agreeToTerms.mockImplementation(async (_: string, id?: string) => {
    if (id) game_ = true;
    else ours = true;
    return done;
  });
});

const agree = async (user: ReturnType<typeof userEvent.setup>) => {
  await user.click(await screen.findByRole("checkbox"));
  await user.click(screen.getByRole("button", { name: "I agree" }));
};

describe("terms in Homebrew Player", () => {
  it("asks for ours first, then for the creator's before the game opens", async () => {
    const user = userEvent.setup();
    render(<PlayerApp />);
    expect(await screen.findByRole("heading", { name: "Before you play" })).toBeInTheDocument();
    expect(mockPlayer.current).not.toHaveBeenCalled();
    await agree(user);
    expect(mockPlayer.agreeToTerms).toHaveBeenCalledWith("ours");

    await user.click(await screen.findByRole("button", { name: "Play" }));
    expect(await screen.findByText(/LUXA Studios, the maker of Homebrew Player, is not part of it/)).toBeInTheDocument();
    expect(mockPlayer.open).not.toHaveBeenCalled();
    await agree(user);
    expect(mockPlayer.agreeToTerms).toHaveBeenCalledWith("theirs", "me.g");
    expect(await screen.findByText("The table")).toBeInTheDocument();
    expect(mockPlayer.open).toHaveBeenCalledWith("me.g");
  });

  it("goes back to the library when the creator's terms are not accepted", async () => {
    const user = userEvent.setup();
    ours = true;
    render(<PlayerApp />);
    await user.click(await screen.findByRole("button", { name: "Play" }));
    await user.click(await screen.findByRole("button", { name: "Back to the library" }));
    expect(await screen.findByRole("heading", { name: "Your games" })).toBeInTheDocument();
    expect(mockPlayer.open).not.toHaveBeenCalled();
  });

  it("asks for both in a standalone game, and closes for a no", async () => {
    const user = userEvent.setup();
    mockPlayer.info.mockResolvedValue({ version: "0.1.0", bundledGame: "g.cfgame" });
    mockPlayer.checkFile.mockResolvedValue({ action: { action: "install" }, manifest: { id: "me.g", publisher: { publicKey: "key" } } });
    render(<PlayerApp />);
    await screen.findByRole("heading", { name: "Before you play" });
    expect(mockPlayer.install).not.toHaveBeenCalled();
    await agree(user);
    await screen.findByRole("heading", { name: "Five Realms" });
    await user.click(screen.getByRole("button", { name: "Quit" }));
    expect(mockPlayer.quit).toHaveBeenCalled();
    expect(mockPlayer.open).not.toHaveBeenCalled();
  });

  it("does not ask a creator who tries the game out", async () => {
    mockPlayer.info.mockResolvedValue({ version: "0.1.0", bundledGame: "g.cfgame", preview: { persona: "new", day: "2026-12-28", ahead: 0 } });
    mockPlayer.checkFile.mockResolvedValue({ action: { action: "install" }, manifest: { id: "me.g", publisher: { publicKey: "key" } } });
    render(<PlayerApp />);
    await waitFor(() => expect(mockPlayer.open).toHaveBeenCalledWith("me.g"));
    expect(mockPlayer.terms).not.toHaveBeenCalled();
  });

  it("shows the terms again from the library", async () => {
    const user = userEvent.setup();
    ours = true;
    render(<PlayerApp />);
    await user.click(await screen.findByRole("button", { name: "Homebrew Player terms" }));
    expect(await screen.findByText(/You agreed to version 1/)).toBeInTheDocument();
  });
});

describe("a creator's terms for players", () => {
  it("starts from a sample, says what is missing, and saves", async () => {
    const user = userEvent.setup();
    mockApi.playerTerms.mockResolvedValue({ text: "", problem: "the game has no terms for its players yet" });
    mockApi.publishDefaults.mockResolvedValue({ defaults: { request: { name: "Five Realms" } }, key: { name: "Test Studio" } });
    mockApi.samplePlayerTerms.mockResolvedValue("1. Hello\n\nBe kind.");
    mockApi.savePlayerTerms.mockImplementation(async (text: string) => ({ text, problem: null }));
    render(
      <MemoryRouter>
        <PlayerTerms />
      </MemoryRouter>,
    );
    expect(await screen.findByText(/You can't publish yet/)).toBeInTheDocument();
    await user.type(screen.getByLabelText("How players reach you"), "a@b.c");
    await user.click(screen.getByRole("button", { name: "Write the sample" }));
    expect(mockApi.samplePlayerTerms).toHaveBeenCalledWith({ game: "Five Realms", name: "Test Studio", contact: "a@b.c", law: "" });
    expect(await screen.findByRole("heading", { name: "1. Hello" })).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Save" }));
    expect(mockApi.savePlayerTerms).toHaveBeenCalledWith("1. Hello\n\nBe kind.");
    expect(await screen.findByText(/^Saved/)).toBeInTheDocument();
    expect(screen.queryByText(/You can't publish yet/)).not.toBeInTheDocument();
    // What the creator wrote is not replaced without asking.
    await user.click(screen.getByRole("button", { name: "Write the sample" }));
    expect(screen.getByRole("dialog", { name: "Replace your terms" })).toBeInTheDocument();
  });
});
