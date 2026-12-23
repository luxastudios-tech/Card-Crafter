// Several windows: what each one tells the others, and what a screen does
// when another window changed the project.
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { useState } from "react";
import { Link, MemoryRouter, Route, Routes } from "react-router-dom";

const tauri = vi.hoisted(() => ({ invoke: vi.fn(), emit: vi.fn(), listeners: [] as ((e: { payload: unknown }) => void)[], label: "main", setTitle: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: tauri.invoke, convertFileSrc: (s: string) => s }));
vi.mock("@tauri-apps/api/event", () => ({
  emit: tauri.emit,
  listen: async (_: string, fn: (e: { payload: unknown }) => void) => {
    tauri.listeners.push(fn);
    return () => tauri.listeners.splice(tauri.listeners.indexOf(fn), 1);
  },
}));
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => ({ label: tauri.label, setTitle: tauri.setTitle }) }));
const refresh = vi.hoisted(() => vi.fn());
vi.mock("./state/AppContext", () => ({ useApp: () => ({ refresh }) }));

import { call } from "./api/client";
import { OtherWindows, screenName } from "./studio/OtherWindows";
import { changeOf, type Change } from "./studio/windows";

const other = (change: Change, from = "side-1") => act(async () => tauri.listeners.forEach((f) => f({ payload: { from, change } })));

function Draft() {
  const [text, setText] = useState("");
  return <input aria-label="Draft" value={text} onChange={(e) => setText(e.target.value)} />;
}
function show(path: string) {
  render(
    <MemoryRouter initialEntries={[path]}>
      <OtherWindows>
        <Routes>
          <Route
            path="*"
            element={
              <>
                <Draft />
                <Link to="/decks/7">A deck</Link>
              </>
            }
          />
        </Routes>
      </OtherWindows>
    </MemoryRouter>,
  );
}

beforeEach(() => {
  cleanup();
  tauri.listeners.length = 0;
  tauri.label = "main";
  [tauri.invoke, tauri.emit, tauri.setTitle, refresh].forEach((f) => f.mockReset());
  tauri.invoke.mockResolvedValue(undefined);
  tauri.emit.mockResolvedValue(undefined);
  tauri.setTitle.mockResolvedValue(undefined);
  (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {};
  return () => delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
});

describe("what a command means for other windows", () => {
  it("knows changes from questions", () => {
    for (const c of ["save_card", "bulk_edit_cards", "trash_cards", "save_rules", "import_card_sheet", "generator_create", "add_demo_decks", "apply_template_version", "save_deck", "restore_checkpoint_cards"]) expect([c, changeOf(c)]).toEqual([c, "data"]);
    for (const c of ["list_cards", "get_setup", "check_deck", "compare_checkpoint", "preview_ruleset", "generator_preview", "test_match_command", "create_backup", "finish_deck", "import_project", "open_window"]) expect([c, changeOf(c)]).toEqual([c, null]);
    expect(changeOf("find_replace_cards", { commit: false })).toBeNull();
    expect(changeOf("import_card_sheet", { options: { commit: false } })).toBeNull();
    expect(changeOf("save_studio_document")).toBe("notes");
    expect(changeOf("update_settings")).toBe("settings");
    expect(changeOf("open_project")).toBe("project");
  });

  it("tells them once the command worked, and closes the extra windows with the project", async () => {
    await call("save_card", {});
    expect(tauri.emit).toHaveBeenCalledWith("homebrew-change", { from: "main", change: "data" });
    tauri.emit.mockClear();
    tauri.invoke.mockRejectedValueOnce(new Error("no"));
    await expect(call("save_card", {})).rejects.toThrow("no");
    expect(tauri.emit).not.toHaveBeenCalled();
    await call("close_project");
    expect(tauri.invoke).toHaveBeenLastCalledWith("close_side_windows");
  });
});

describe("a screen when another window changed something", () => {
  it("keeps unsaved work until asked to load again", async () => {
    const user = userEvent.setup();
    show("/cards/5");
    await user.type(screen.getByLabelText("Draft"), "half done");
    await other("data", "main");
    expect(screen.queryByText(/changed in another window/)).not.toBeInTheDocument();
    await other("notes");
    expect(screen.queryByText(/changed in another window/)).not.toBeInTheDocument();
    await other("data");
    expect(screen.getByText(/changed in another window/)).toBeInTheDocument();
    expect(screen.getByLabelText("Draft")).toHaveValue("half done");
    await user.click(screen.getByRole("button", { name: "Load it again" }));
    expect(screen.getByLabelText("Draft")).toHaveValue("");
    expect(screen.queryByText(/changed in another window/)).not.toBeInTheDocument();
  });

  it("loads lists again by itself, and follows settings and projects", async () => {
    const user = userEvent.setup();
    show("/dashboard");
    await user.type(screen.getByLabelText("Draft"), "x");
    await other("notes");
    expect(screen.getByLabelText("Draft")).toHaveValue("");
    expect(refresh).not.toHaveBeenCalled();
    await other("settings");
    await other("project");
    expect(refresh).toHaveBeenCalledTimes(2);
  });

  it("shows a match in one window at a time", async () => {
    const user = userEvent.setup();
    show("/bench");
    expect(tauri.emit).toHaveBeenCalledWith("homebrew-change", { from: "main", change: { screen: "/bench" } });
    await other({ screen: "/game" });
    expect(screen.getByLabelText("Draft")).toBeInTheDocument();
    await other({ screen: "/bench" });
    expect(screen.getByRole("heading", { name: "Test bench is open in another window" })).toBeInTheDocument();
    expect(screen.queryByLabelText("Draft")).not.toBeInTheDocument();
    tauri.emit.mockClear();
    await user.click(screen.getByRole("button", { name: "Use it here" }));
    expect(tauri.emit).toHaveBeenCalledWith("homebrew-change", { from: "main", change: { screen: "/bench" } });
    expect(screen.getByLabelText("Draft")).toBeInTheDocument();
  });

  it("opens links with Ctrl in a window of their own and names extra windows", async () => {
    tauri.label = "side-2";
    const user = userEvent.setup();
    render(
      <MemoryRouter initialEntries={["/cards/5"]}>
        <OtherWindows>
          <a href="#/decks/7">A deck</a>
          <a href="#/x" onClick={(e) => e.preventDefault()}>
            Plain
          </a>
        </OtherWindows>
      </MemoryRouter>,
    );
    expect(tauri.setTitle).toHaveBeenCalledWith("Cards - Homebrew");
    await user.click(screen.getByText("Plain"));
    expect(tauri.invoke).not.toHaveBeenCalled();
    tauri.invoke.mockRejectedValueOnce(new Error("at most 8 extra windows"));
    await user.keyboard("{Control>}");
    await user.click(screen.getByText("A deck"));
    await user.keyboard("{/Control}");
    expect(tauri.invoke).toHaveBeenCalledWith("open_window", { path: "/decks/7" });
    await waitFor(() => expect(screen.getByText(/at most 8 extra windows/)).toBeInTheDocument());
  });

  it("names screens", () => {
    expect(["/", "/cards", "/cards/5", "/bench", "/nowhere"].map(screenName)).toEqual(["Home", "Cards", "Cards", "Test bench", "Homebrew"]);
  });
});
