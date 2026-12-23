// Undo and redo of saved changes: what the buttons name, when the keys are
// theirs, and what a screen does afterwards.
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { useState } from "react";
import { MemoryRouter, Route, Routes, useLocation } from "react-router-dom";

const tauri = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: tauri.invoke, convertFileSrc: (s: string) => s }));
vi.mock("./state/AppContext", () => ({ useApp: () => ({ refresh: vi.fn() }) }));

import { call } from "./api/client";
import { OtherWindows } from "./studio/OtherWindows";
import { UndoButtons } from "./studio/UndoButtons";
import { useUnsaved } from "./studio/unsaved";

let state = { undo: null as string | null, redo: null as string | null, undoSteps: 0, redoSteps: 0 };
let undoChange: (redo: boolean) => unknown;
const undone = () => tauri.invoke.mock.calls.filter(([c]) => c === "undo_change").map(([, a]) => (a as { redo: boolean }).redo);

function Page() {
  const [text, setText] = useState("");
  useUnsaved(text !== "");
  return (
    <>
      <p>at {useLocation().pathname}</p>
      <input aria-label="Draft" value={text} onChange={(e) => setText(e.target.value)} />
      <input aria-label="Tick" type="checkbox" />
    </>
  );
}
async function show(path: string) {
  render(
    <MemoryRouter initialEntries={[path]}>
      <UndoButtons />
      <OtherWindows>
        <Routes>
          <Route path="*" element={<Page />} />
        </Routes>
      </OtherWindows>
    </MemoryRouter>,
  );
  await waitFor(() => expect(tauri.invoke).toHaveBeenCalledWith("undo_state", undefined));
  await act(async () => undefined);
}
const ctrl = (key: string, target: Element = document.body, more = {}) => act(async () => void fireEvent.keyDown(target, { key, ctrlKey: true, ...more }));

beforeEach(() => {
  cleanup();
  tauri.invoke.mockReset();
  state = { undo: "Save card: Kindle", redo: null, undoSteps: 1, redoSteps: 0 };
  undoChange = (redo) => {
    state = redo ? { undo: "Save card: Kindle", redo: null, undoSteps: 1, redoSteps: 0 } : { undo: null, redo: "Save card: Kindle", undoSteps: 0, redoSteps: 1 };
    return { label: "Save card: Kindle", touched: [{ table: "cards", id: "c1", gone: !redo }], state };
  };
  tauri.invoke.mockImplementation(async (cmd: string, args?: { redo: boolean }) => (cmd === "undo_state" ? state : cmd === "undo_change" ? undoChange(args!.redo) : undefined));
});

describe("undo and redo", () => {
  it("names what it takes back, and follows what is saved", async () => {
    state = { undo: null, redo: null, undoSteps: 0, redoSteps: 0 };
    await show("/decks");
    expect(screen.getByRole("button", { name: "Undo" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Redo" })).toBeDisabled();
    state = { undo: "Save card: Kindle", redo: null, undoSteps: 1, redoSteps: 0 };
    await act(() => call("save_card", {}));
    await userEvent.click(await screen.findByRole("button", { name: "Undo: Save card: Kindle" }));
    expect(screen.getByRole("status")).toHaveTextContent("Undone: Save card: Kindle");
    await userEvent.click(screen.getByRole("button", { name: "Redo: Save card: Kindle" }));
    expect(screen.getByRole("status")).toHaveTextContent("Redone: Save card: Kindle");
    expect(undone()).toEqual([false, true]);
  });

  it("has keys, but not in a text box, a dialog or a screen with its own", async () => {
    await show("/decks");
    await ctrl("z", screen.getByLabelText("Draft"));
    expect(undone()).toEqual([]);
    const dialog = document.createElement("div");
    dialog.setAttribute("aria-modal", "true");
    document.body.append(dialog);
    await ctrl("z");
    expect(undone()).toEqual([]);
    dialog.remove();
    await ctrl("y");
    expect(undone()).toEqual([]);
    await ctrl("z", screen.getByLabelText("Tick"));
    await ctrl("Z", document.body, { shiftKey: true });
    await ctrl("z");
    await ctrl("y");
    expect(undone()).toEqual([false, true, false, true]);
    cleanup();
    tauri.invoke.mockClear();
    for (const own of ["/bench", "/game", "/table-designer", "/templates/t1"]) {
      await show(own);
      expect(screen.queryByRole("button", { name: /^Undo/ })).toBeNull();
      await ctrl("z");
      cleanup();
    }
    expect(undone()).toEqual([]);
  });

  it("asks before a screen with unsaved work is loaded again", async () => {
    await show("/decks/d1");
    const user = userEvent.setup();
    await user.type(screen.getByLabelText("Draft"), "x");
    await ctrl("z");
    expect(undone()).toEqual([]);
    await user.click(screen.getByRole("button", { name: /^Undo:/ }));
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    expect(undone()).toEqual([]);
    expect(screen.getByLabelText("Draft")).toHaveValue("x");
    await user.click(screen.getByRole("button", { name: /^Undo:/ }));
    await user.click(screen.getByRole("button", { name: "Undo and reload" }));
    expect(undone()).toEqual([false]);
    await waitFor(() => expect(screen.getByLabelText("Draft")).toHaveValue(""));
    // Nothing unsaved any more: no question.
    await user.click(screen.getByRole("button", { name: /^Redo:/ }));
    expect(undone()).toEqual([false, true]);
  });

  it("leaves the screen of something that is gone", async () => {
    await show("/cards/c1");
    await ctrl("z");
    expect(await screen.findByText("at /cards")).toBeInTheDocument();
  });

  it("says why a change can not be undone, and reads the list again", async () => {
    undoChange = () => {
      state = { undo: null, redo: null, undoSteps: 0, redoSteps: 0 };
      throw { code: "validation", message: "could not undo it" };
    };
    await show("/decks");
    await ctrl("z");
    expect(await screen.findByText(/could not undo it/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Undo" })).toBeDisabled();
  });
});
