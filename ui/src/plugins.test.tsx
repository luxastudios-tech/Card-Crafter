// Official plugins: the Plugins page, and reading a card's text.
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router-dom";
import { beforeEach, describe, expect, it, vi } from "vitest";

const mock = vi.hoisted(() => ({
  list: vi.fn(),
  inspect: vi.fn(),
  install: vi.fn(),
  switch: vi.fn(),
  goBack: vi.fn(),
  remove: vi.fn(),
  download: vi.fn(),
  cancelDownload: vi.fn(),
  removeDownload: vi.fn(),
  cardTextReader: vi.fn(),
  readCardText: vi.fn(),
  cancel: vi.fn(),
  pickPlugin: vi.fn(),
  sign: vi.fn(),
  savePlugin: vi.fn(),
  pickFile: vi.fn(),
}));
vi.mock("./plugins/pluginApi", () => ({ pluginApi: mock }));

import type { Ability } from "./api/types";
import { FromTextDialog } from "./plugins/FromTextDialog";
import { gameFacts } from "./plugins/gameFacts";
import type { InstalledPlugin } from "./plugins/pluginApi";
import { PluginsPanel } from "./plugins/PluginsPanel";
import { demoSnapshot } from "./test/demoSnapshot";
import { effectLibrary } from "./test/effectLibrary";

const snap = demoSnapshot();

const model = { id: "model", name: "Language model", size: 2740937888, url: "https://example.com/m", license: "Apache 2.0" };
const manifest = { id: "cardforge.assistant", name: "Creator assistant", version: "0.2.0", description: "Reads card text.", access: ["project.setup", "project.cards"], hosts: [], downloads: [model] };
const installed = (more: Partial<InstalledPlugin> = {}): InstalledPlugin => ({ id: manifest.id, on: true, version: "0.2.0", previous: null, manifest, downloads: [{ ...model, ready: false }], problem: null, ...more });

beforeEach(() => {
  Object.values(mock).forEach((f) => f.mockReset().mockResolvedValue(undefined));
  mock.list.mockResolvedValue({ plugins: [installed()], ready: true, signer: false });
});

describe("Plugins page", () => {
  it("installs nothing while no official key is known", async () => {
    mock.list.mockResolvedValue({ plugins: [], ready: false, signer: false });
    render(<PluginsPanel />);
    expect(await screen.findByText(/no official plugins for this version/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Install a plugin…" })).toBeDisabled();
  });

  it("shows what a plugin may do before installing it", async () => {
    const user = userEvent.setup();
    mock.list.mockResolvedValue({ plugins: [], ready: true, signer: false });
    mock.pickPlugin.mockResolvedValue("C:/a.cfplugin");
    mock.inspect.mockResolvedValue({ manifest, replaces: null, problem: null });
    render(<PluginsPanel />);
    await waitFor(() => expect(screen.getByRole("button", { name: "Install a plugin…" })).toBeEnabled());
    await user.click(screen.getByRole("button", { name: "Install a plugin…" }));
    const dialog = await screen.findByRole("dialog", { name: "Install Creator assistant?" });
    expect(dialog).toHaveTextContent("Runs a program on this computer");
    expect(dialog).toHaveTextContent("Language model (2.6 GB)");
    expect(mock.install).not.toHaveBeenCalled();
    await user.click(within(dialog).getByRole("button", { name: "Install" }));
    expect(mock.install).toHaveBeenCalledWith("C:/a.cfplugin");
  });

  it("does not install what can't run here", async () => {
    const user = userEvent.setup();
    mock.pickPlugin.mockResolvedValue("C:/a.cfplugin");
    mock.inspect.mockResolvedValue({ manifest, replaces: null, problem: "It needs a newer Homebrew." });
    render(<PluginsPanel />);
    await waitFor(() => expect(screen.getByRole("button", { name: "Install a plugin…" })).toBeEnabled());
    await user.click(screen.getByRole("button", { name: "Install a plugin…" }));
    const dialog = await screen.findByRole("dialog", { name: "Creator assistant can't be installed" });
    await user.click(within(dialog).getByRole("button", { name: "OK" }));
    expect(mock.install).not.toHaveBeenCalled();
  });

  it("downloads with progress, can stop, and says what went wrong", async () => {
    const user = userEvent.setup();
    let fail: (e: unknown) => void = () => undefined;
    mock.download.mockImplementation((_p, _d, _f, on: (n: number) => void) => {
      on(1024 ** 3);
      return new Promise((_, reject) => (fail = reject));
    });
    render(<PluginsPanel />);
    await user.click(await screen.findByRole("button", { name: "Download" }));
    expect(await screen.findByText("1.0 GB of 2.6 GB")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Stop" }));
    expect(mock.cancelDownload).toHaveBeenCalledWith(manifest.id, "model");
    fail({ code: "other", message: "the download stopped early" });
    expect(await screen.findByRole("alert")).toHaveTextContent("the download stopped early");
    expect(screen.getByRole("button", { name: "Download" })).toBeInTheDocument();
  });

  it("signs only where the official key is", async () => {
    const user = userEvent.setup();
    const { unmount } = render(<PluginsPanel />);
    await screen.findByRole("checkbox", { name: "On" });
    expect(screen.queryByText("Sign a plugin")).toBeNull();
    unmount();
    mock.list.mockResolvedValue({ plugins: [], ready: true, signer: true });
    mock.pickPlugin.mockResolvedValue("C:/a.cfplugin");
    mock.savePlugin.mockResolvedValue("C:/b.cfplugin");
    mock.sign.mockResolvedValue(manifest);
    render(<PluginsPanel />);
    await user.click(await screen.findByRole("button", { name: "Sign…" }));
    expect(mock.sign).toHaveBeenCalledWith("C:/a.cfplugin", "C:/b.cfplugin");
    expect(await screen.findByText(/Signed Creator assistant 0.2.0/)).toBeInTheDocument();
  });

  it("switches off and goes back a version", async () => {
    const user = userEvent.setup();
    mock.list.mockResolvedValue({ plugins: [installed({ previous: "0.1.0" })], ready: true, signer: false });
    render(<PluginsPanel />);
    await user.click(await screen.findByRole("checkbox", { name: "On" }));
    expect(mock.switch).toHaveBeenCalledWith(manifest.id, false);
    await waitFor(() => expect(screen.getByRole("button", { name: "Go back to 0.1.0" })).toBeEnabled());
    await user.click(screen.getByRole("button", { name: "Go back to 0.1.0" }));
    expect(mock.goBack).toHaveBeenCalledWith(manifest.id);
  });
});

const draw = (count: number): Ability => ({ id: `d${count}`, trigger: { event: "played", source: { who: "this" } }, steps: [{ do: "effect", effect: "cardforge.draw", params: { count }, target: "controller" }] });

describe("abilities from text", () => {
  const onAdd = vi.fn();
  const show = (text = "Draw 2 cards.") => {
    onAdd.mockReset();
    return render(
      <MemoryRouter>
        <FromTextDialog snap={snap} ctx={{ snap, library: effectLibrary }} cards={[{ value: "sk", label: "Skeleton" }]} card={{ name: "Insight", type: "Spell", text }} room={20} onAdd={onAdd} onClose={() => undefined} />
      </MemoryRouter>,
    );
  };

  it("points to Settings when the plugin or its model is missing", async () => {
    mock.cardTextReader.mockResolvedValue(null);
    const { unmount } = show();
    expect(await screen.findByText(/needs the assistant plugin/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Read the text" })).toBeDisabled();
    unmount();
    mock.cardTextReader.mockResolvedValue(installed());
    show();
    expect(await screen.findByText(/still needs Language model/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Read the text" })).toBeDisabled();
  });

  it("adds only what the creator ticks, and leaves doubtful ones unticked", async () => {
    const user = userEvent.setup();
    mock.cardTextReader.mockResolvedValue(installed({ downloads: [{ ...model, ready: true }] }));
    mock.readCardText.mockResolvedValue([
      { text: "Draw 2 cards.", ability: draw(2), notes: [] },
      { text: "Draw three cards.", ability: draw(4), notes: ["The numbers are not the same."] },
      { text: "Flip a coin.", problem: "The assistant can't make this yet: a coin flip.", notes: [] },
    ]);
    show();
    await waitFor(() => expect(screen.getByRole("button", { name: "Read the text" })).toBeEnabled());
    await user.click(screen.getByRole("button", { name: "Read the text" }));
    const found = await screen.findByRole("list", { name: "What the assistant found" });
    const [good, doubtful] = within(found).getAllByRole("checkbox");
    expect(good).toBeChecked();
    expect(doubtful).not.toBeChecked();
    expect(found).toHaveTextContent("a coin flip. Build this one yourself.");
    expect(onAdd).not.toHaveBeenCalled();
    await user.click(screen.getByRole("button", { name: "Add ability" }));
    expect(onAdd).toHaveBeenCalledWith([draw(2)]);
    expect(mock.readCardText.mock.calls[0][0]).toMatchObject({ text: "Draw 2 cards.", cardName: "Insight", cardType: "Spell" });
  });

  it("stops when asked, and when closed", async () => {
    const user = userEvent.setup();
    mock.cardTextReader.mockResolvedValue(installed({ downloads: [] }));
    mock.readCardText.mockReturnValue(new Promise(() => undefined));
    const { unmount } = show();
    await waitFor(() => expect(screen.getByRole("button", { name: "Read the text" })).toBeEnabled());
    await user.click(screen.getByRole("button", { name: "Read the text" }));
    await user.click(screen.getByRole("button", { name: "Stop" }));
    expect(mock.cancel).toHaveBeenCalledTimes(1);
    await user.click(screen.getByRole("button", { name: "Read the text" }));
    unmount();
    expect(mock.cancel).toHaveBeenCalledTimes(2);
  });

  it("sends names of the game, and only cards the text mentions", () => {
    const cards = [
      { value: "sk", label: "Skeleton" },
      { value: "x", label: "Secret Card" },
    ];
    const facts = gameFacts(snap, cards, "Create two skeletons.");
    expect(facts.cards).toEqual([{ id: "sk", name: "Skeleton" }]);
    expect(facts.stats).toContainEqual({ id: "health", name: "Health" });
    expect(facts.cardTypes.some((t) => t.fights)).toBe(true);
    expect([facts.deck, facts.play]).toEqual(["deck", "field"]);
  });
});
