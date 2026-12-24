import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { FrontEnd, GameRules, SetupSnapshot } from "./api/types";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";
import { config, info, projectView } from "./test/fixtures";

const mockApi = vi.hoisted(() => ({
  getAppInfo: vi.fn(),
  getConfig: vi.fn(),
  currentProject: vi.fn(),
  getSetup: vi.fn(),
  listCards: vi.fn(),
  listAssets: vi.fn(),
  saveRules: vi.fn(),
  testPackStatus: vi.fn(),
  customEffectReport: vi.fn(),
  logFrontendError: vi.fn(),
}));
vi.mock("./api/client", async (orig) => ({ ...(await orig<typeof import("./api/client")>()), api: mockApi }));

import { App } from "./App";
import { FrontEndShell } from "./frontend/FrontEndShell";
import { framePosition, spread } from "./frontend/motion";
import { setAnimationsEnabled } from "./vfx/useTableVisuals";

const cards = demoCards();
let stored: SetupSnapshot;

const front = (more: Partial<FrontEnd> = {}): FrontEnd => ({
  enabled: true,
  startScreen: "home",
  screens: [
    { id: "home", name: "Home", blocks: [{ id: "b1", kind: "button", label: "Onward", action: { type: "screen", screenId: "next" }, box: { x: 10, y: 10, w: 20, h: 10 } }] },
    { id: "next", name: "Next", blocks: [{ id: "b1", kind: "button", label: "Return", action: { type: "back" }, box: { x: 10, y: 10, w: 20, h: 10 } }] },
  ],
  ...more,
});

const shell = (f: FrontEnd) =>
  render(
    <FrontEndShell front={f} snap={{ ...stored, rules: { ...stored.rules, frontEnd: f } }} cards={cards} gameName="Five Realms" gameKey="g" profile={null} saveProfile={async (p) => p} ownership={null} renderBuiltIn={() => <p>Built in</p>} music={false} />,
  );

beforeEach(() => {
  localStorage.clear();
  Object.values(mockApi).forEach((f) => f.mockReset());
  stored = demoSnapshot();
  mockApi.getAppInfo.mockResolvedValue(info);
  mockApi.getConfig.mockResolvedValue(config);
  mockApi.currentProject.mockResolvedValue(projectView);
  mockApi.getSetup.mockImplementation(async () => structuredClone(stored));
  mockApi.listCards.mockResolvedValue(cards);
  mockApi.listAssets.mockResolvedValue([]);
  mockApi.saveRules.mockImplementation(async (rules: GameRules) => {
    stored = { ...stored, rules };
    return rules;
  });
  mockApi.customEffectReport.mockResolvedValue({ dependencies: [], warnings: [] });
  mockApi.logFrontendError.mockResolvedValue(undefined);
});
afterEach(() => vi.useRealTimers());

describe("movement in the front end", () => {
  it("shows the old screen on its way out, then only the new one, and plays back in reverse", () => {
    vi.useFakeTimers();
    const { container } = shell(front({ transition: { kind: "slide", ms: 400 } }));
    fireEvent.click(screen.getByRole("button", { name: "Onward" }));
    const leaving = container.querySelector(".fm-page.leaving")!;
    expect(leaving).toHaveClass("slide");
    expect(leaving).not.toHaveClass("back");
    expect(leaving).toHaveAttribute("aria-hidden", "true");
    expect(container.querySelector(".fm-page.entering")).toHaveTextContent("Return");
    // The page on its way out cannot be found or pressed.
    expect(screen.queryByRole("button", { name: "Onward" })).not.toBeInTheDocument();
    act(() => void vi.advanceTimersByTime(450));
    expect(container.querySelectorAll(".fm-page")).toHaveLength(1);
    expect(container.querySelector(".entering")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Return" }));
    expect(container.querySelector(".fm-page.leaving")).toHaveClass("slide", "back");
    act(() => void vi.advanceTimersByTime(450));
    expect(screen.getByRole("button", { name: "Onward" })).toBeInTheDocument();
  });

  it("a screen can open in its own way, and nothing moves for players who turned animations off", () => {
    const f = front({ transition: { kind: "fade", ms: 400 } });
    f.screens![1].transition = { kind: "none", ms: 350 };
    const one = shell(f);
    fireEvent.click(screen.getByRole("button", { name: "Onward" }));
    expect(one.container.querySelector(".leaving")).toBeNull();
    one.unmount();
    setAnimationsEnabled(false);
    const two = shell(front({ transition: { kind: "fade", ms: 400 } }));
    expect(two.container.querySelector(".front-root")).toHaveClass("front-still");
    fireEvent.click(screen.getByRole("button", { name: "Onward" }));
    expect(two.container.querySelector(".leaving")).toBeNull();
    expect(screen.getByRole("button", { name: "Return" })).toBeInTheDocument();
  });

  it("a front end without movement is drawn as before", () => {
    const { container } = shell(front());
    expect(container.querySelector('[class*="fm-"]')).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Onward" }));
    expect(container.querySelector('[class*="fm-"]')).toBeNull();
  });

  it("draws particles, scenery, copies and block movement", () => {
    const f = front({ theme: { backdrop: { seconds: 40, particles: { kind: "snow", count: 25 } }, button: { hoverMotion: "grow", pressMotion: "bounce" } } });
    f.screens![0].blocks!.push(
      { id: "g", name: "Meadow", kind: "scenery", scene: "grass", box: { x: 0, y: 80, w: 100, h: 20 } },
      { id: "i", name: "Reeds", kind: "image", assetId: "a1", scatter: { count: 12, width: 8, vary: 30, mirror: true }, motion: { loop: "sway" }, box: { x: 0, y: 60, w: 100, h: 20 } },
      { id: "t", kind: "text", text: "Hello", motion: { enter: "fade", enterDelay: 300, loop: "float" }, box: { x: 20, y: 20, w: 40, h: 10 } },
    );
    f.screens![1].blocks![0] = { ...f.screens![1].blocks![0], style: { hoverMotion: "none" } } as never;
    const { container } = shell(f);
    expect(container.querySelectorAll(".fm-snow > span")).toHaveLength(25);
    expect(screen.getByRole("img", { name: "Meadow" }).querySelectorAll("path.fm-loop-sway").length).toBeGreaterThan(50);
    const reeds = screen.getByRole("img", { name: "Reeds" });
    expect(reeds.querySelectorAll(".fm-copy.fm-loop-sway")).toHaveLength(12);
    // The copies move, not the whole field.
    expect(reeds.closest(".fm-layer")).toBeNull();
    expect(screen.getByText("Hello").closest(".fm-enter-fade")).toBeInTheDocument();
    expect(screen.getByText("Hello").closest(".fm-loop-float")).toHaveStyle({ transformOrigin: "40% 25%" });
    const onward = screen.getByRole("button", { name: "Onward" });
    expect(onward).toHaveClass("fm-hover-grow", "fm-press-bounce");
    fireEvent.click(onward);
    // A block's own choice wins over the theme's.
    expect(screen.getByRole("button", { name: "Return" })).not.toHaveClass("fm-hover-grow");
  });

  it("reads sprite sheets left to right, then down", () => {
    const s = { columns: 4, rows: 2, fps: 10 };
    expect(framePosition(s, 0)).toBe("0% 0%");
    expect(framePosition(s, 3)).toBe("100% 0%");
    expect(framePosition(s, 4)).toBe("0% 100%");
    expect(framePosition({ columns: 1, rows: 1, fps: 1 }, 0)).toBe("0% 0%");
    for (let i = 0; i < 200; i++) expect(spread(i, 3)).toBeGreaterThanOrEqual(0);
  });

  it("is set up in the Front End tab and saved without leftovers", async () => {
    const user = userEvent.setup();
    stored.rules = { ...stored.rules, frontEnd: front() };
    window.location.hash = "#/front-end";
    render(<App />);
    await user.click(await screen.findByRole("button", { name: "Add animated scenery" }));
    await user.selectOptions(screen.getByRole("combobox", { name: "Scenery" }), "Trees in the wind");
    await user.click(screen.getByText("Movement", { selector: "summary" }));
    const move = await screen.findByRole("group", { name: "Movement" });
    await user.selectOptions(within(move).getByRole("combobox", { name: "Appears" }), "From below");
    fireEvent.change(within(move).getByRole("spinbutton", { name: "Waits (milliseconds)" }), { target: { value: "250" } });
    await user.selectOptions(within(move).getByRole("combobox", { name: "Then" }), "Drifts side to side");
    await user.selectOptions(within(move).getByRole("combobox", { name: "Then" }), "Stands still");
    await user.click(screen.getByRole("tab", { name: "Theme" }));
    const theme = screen.getByRole("region", { name: "Theme" });
    await user.selectOptions(within(theme).getByRole("combobox", { name: "Screens change" }), "Zoom");
    await user.selectOptions(within(theme).getByRole("combobox", { name: "In the air" }), "Fireflies");
    await user.click(screen.getByRole("button", { name: "Save front end" }));
    await waitFor(() => expect(mockApi.saveRules).toHaveBeenCalled());
    const f = (mockApi.saveRules.mock.calls.at(-1)![0] as GameRules).frontEnd!;
    expect(f.transition).toEqual({ kind: "zoom", ms: 350 });
    expect(f.theme).toEqual({ backdrop: { seconds: 40, particles: { kind: "fireflies", count: 40 } } });
    expect(f.screens![0].blocks!.at(-1)).toMatchObject({ kind: "scenery", scene: "trees", motion: { enter: "fromBottom", enterDelay: 250 } });
    expect(f.screens![0].blocks!.at(-1)!.motion).toEqual({ enter: "fromBottom", enterDelay: 250 });
    expect(f.screens![0]).not.toHaveProperty("backdrop");
  });
});
