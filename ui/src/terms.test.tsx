import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import file from "../../TERMS.txt?raw";
import type { TermsView } from "./api/types";
import { config, info } from "./test/fixtures";

// The core hands the text over with the same line ends on every computer.
const text = file.replace(/\r\n/g, "\n");

const mockApi = vi.hoisted(() =>
  Object.fromEntries(
    ["getAppInfo", "getConfig", "currentProject", "listProjects", "discoverEffects", "termsOfUse", "agreeToTerms", "quitApp", "logFrontendError"].map((k) => [k, vi.fn()]),
  ),
);
vi.mock("./api/client", async (orig) => {
  const actual = await orig<typeof import("./api/client")>();
  return { ...actual, api: mockApi };
});
vi.mock("./api/dialogs", () => ({ dialogs: {} }));

import { App } from "./App";

const agreement = { version: "2", textSha256: "x", agreedAt: "2026-12-28T17:00:00Z", appVersion: "0.1.0" };

const statements = ["I have read them.", "I am old enough.", "I understand the limits."];
const terms = (over: Partial<TermsView> = {}): TermsView => ({ title: "Homebrew Terms of Use", version: "2", text, textSha256: "hash", statements, agreement: null, recordChanged: false, ...over });

beforeEach(() => {
  window.location.hash = "#/";
  Object.values(mockApi).forEach((f) => f.mockReset().mockResolvedValue(undefined));
  mockApi.getAppInfo.mockResolvedValue({ ...info, termsAccepted: false });
  mockApi.getConfig.mockResolvedValue(config);
  mockApi.currentProject.mockResolvedValue(null);
  mockApi.listProjects.mockResolvedValue([]);
  mockApi.discoverEffects.mockResolvedValue({ effects: [], conflicts: [] });
  mockApi.termsOfUse.mockResolvedValue(terms());
});

describe("terms of use", () => {
  it("shows nothing of the app until every box is ticked and agreed to", async () => {
    const user = userEvent.setup();
    render(<App />);
    expect(await screen.findByRole("heading", { name: "4. Your own terms for your players" })).toBeInTheDocument();
    expect(screen.queryByRole("navigation", { name: "Main" })).toBeNull();
    const boxes = screen.getAllByRole("checkbox");
    expect(boxes).toHaveLength(3);
    const agree = screen.getByRole("button", { name: "I agree" });
    for (const box of boxes) {
      expect(box).not.toBeChecked();
      expect(agree).toBeDisabled();
      await user.click(box);
    }
    mockApi.agreeToTerms.mockImplementation(async () => {
      mockApi.getAppInfo.mockResolvedValue(info);
      return agreement;
    });
    await user.click(agree);
    expect(await screen.findByRole("heading", { name: "Welcome to Homebrew" })).toBeInTheDocument();
    expect(mockApi.agreeToTerms).toHaveBeenCalledExactlyOnceWith("hash");
  });

  it("has to be scrolled to the end first", async () => {
    const height = vi.spyOn(HTMLElement.prototype, "scrollHeight", "get").mockReturnValue(2000);
    const seen = vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(400);
    render(<App />);
    const page = await screen.findByRole("region", { name: "Homebrew Terms of Use" });
    expect(screen.getAllByRole("checkbox")[0]).toBeDisabled();
    page.scrollTop = 900;
    fireEvent.scroll(page);
    expect(screen.getAllByRole("checkbox")[0]).toBeDisabled();
    page.scrollTop = 1600;
    fireEvent.scroll(page);
    expect(screen.getAllByRole("checkbox")[0]).toBeEnabled();
    height.mockRestore();
    seen.mockRestore();
  });

  it("says when the record was changed", async () => {
    mockApi.termsOfUse.mockResolvedValue(terms({ recordChanged: true }));
    render(<App />);
    expect(await screen.findByText(/was changed or damaged/)).toBeInTheDocument();
  });

  it("stays on the terms when the agreement could not be saved", async () => {
    const user = userEvent.setup();
    mockApi.agreeToTerms.mockRejectedValue(new Error("disk full"));
    render(<App />);
    await screen.findByRole("heading", { name: "1. Who can agree" });
    for (const box of screen.getAllByRole("checkbox")) await user.click(box);
    await user.click(screen.getByRole("button", { name: "I agree" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("disk full");
    expect(screen.queryByRole("navigation", { name: "Main" })).toBeNull();
  });

  it("closes Homebrew for someone who does not agree", async () => {
    const user = userEvent.setup();
    render(<App />);
    await user.click(await screen.findByRole("button", { name: "Quit" }));
    expect(mockApi.quitApp).toHaveBeenCalled();
    expect(mockApi.agreeToTerms).not.toHaveBeenCalled();
  });

  it("can be read again in Settings, with the date", async () => {
    const user = userEvent.setup();
    mockApi.getAppInfo.mockResolvedValue(info);
    mockApi.termsOfUse.mockResolvedValue(terms({ agreement }));
    window.location.hash = "#/settings";
    render(<App />);
    await user.click(await screen.findByRole("button", { name: "Terms of use" }));
    await waitFor(() => expect(screen.getByRole("dialog", { name: "Terms of use" })).toHaveTextContent("You agreed to version 2"));
    expect(screen.getByRole("heading", { name: "12. No warranty" })).toBeInTheDocument();
  });
});
