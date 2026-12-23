import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { config, info, projectView } from "./test/fixtures";

const mockApi = vi.hoisted(() => ({
  getAppInfo: vi.fn(),
  getConfig: vi.fn(),
  currentProject: vi.fn(),
  testMatchView: vi.fn(),
  tableMatchView: vi.fn(),
  logFrontendError: vi.fn(),
}));
const mockDialogs = vi.hoisted(() => ({ pickReports: vi.fn(), saveReport: vi.fn() }));
const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", async (orig) => ({ ...(await orig<object>()), invoke }));
vi.mock("./api/dialogs", () => ({ dialogs: mockDialogs }));
vi.mock("./api/client", async (orig) => {
  const actual = await orig<typeof import("./api/client")>();
  return { ...actual, api: mockApi };
});

import { App } from "./App";
import type { InstalledGame } from "./player/api";
import { ReportButton } from "./player/ReportButton";

const reports = [
  { file: "2.json", gameVersion: "1.1.0", writtenAt: "2026-12-22T18:00:00Z", tester: "Kim", note: "Stuck.", turn: 4, done: true },
  { file: "1.json", gameVersion: "1.0.0", writtenAt: "2026-12-21T18:00:00Z", tester: "", note: "Too long.", turn: null, done: false },
];
let answers: Record<string, unknown>;

beforeEach(() => {
  Object.values(mockApi).forEach((f) => f.mockReset());
  Object.values(mockDialogs).forEach((f) => f.mockReset());
  localStorage.clear();
  mockApi.getAppInfo.mockResolvedValue(info);
  mockApi.getConfig.mockResolvedValue(config);
  mockApi.currentProject.mockResolvedValue(projectView);
  mockApi.testMatchView.mockResolvedValue(null);
  mockApi.logFrontendError.mockResolvedValue(undefined);
  answers = { tester_reports: reports, run_card_tests: [] };
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string, args: { path?: string }) => {
    if (cmd === "add_tester_report" && args.path?.includes("bad")) throw new Error("this file is not a tester report");
    return answers[cmd];
  });
});

describe("Tester reports", () => {
  it("lists what is still open first, and only offers a match that exists", async () => {
    window.location.hash = "#/reports";
    render(<App />);
    const list = await screen.findByRole("list", { name: "Tester reports" });
    const rows = await within(list).findAllByRole("listitem");
    expect(rows[0]).toHaveTextContent("Too long.");
    expect(rows[0]).toHaveTextContent("No name");
    expect(within(rows[0]).queryByRole("button", { name: "Watch" })).not.toBeInTheDocument();
    expect(rows[1]).toHaveTextContent("turn 4 of a match");
    const user = userEvent.setup();
    await user.click(within(rows[0]).getByRole("checkbox", { name: "Done" }));
    expect(invoke).toHaveBeenCalledWith("set_tester_report_done", { file: "1.json", done: true });
  });

  it("adds several files and says which one could not be read", async () => {
    window.location.hash = "#/reports";
    const user = userEvent.setup();
    mockDialogs.pickReports.mockResolvedValue(["/in/good.cfreport", "/in/bad.cfreport"]);
    render(<App />);
    await user.click(await screen.findByRole("button", { name: "Add reports…" }));
    expect(await screen.findByText("Added 1 report.")).toBeInTheDocument();
    expect(screen.getByRole("alert")).toHaveTextContent("bad.cfreport: this file is not a tester report");
  });
});

describe("the Report button of a tester version", () => {
  const game = { id: "me.game", name: "My Game!", version: "1.1.0", tester: true } as InstalledGame;
  it("saves the note with the running match", async () => {
    const user = userEvent.setup();
    answers = { get_profile: { name: "Kim" }, write_tester_report: "/out/r.cfreport" };
    mockApi.tableMatchView.mockResolvedValue({});
    mockDialogs.saveReport.mockResolvedValue("/out/r.cfreport");
    render(<ReportButton game={game} />);
    await user.click(screen.getByRole("button", { name: "Report" }));
    const save = screen.getByRole("button", { name: "Save report…" });
    expect(save).toBeDisabled();
    await user.type(screen.getByLabelText("What happened?"), "It broke");
    await user.click(save);
    expect(mockDialogs.saveReport.mock.calls[0][0]).toMatch(/^report-my-game-\d{8}-\d{4}\.cfreport$/);
    await waitFor(() => expect(invoke).toHaveBeenCalledWith("write_tester_report", { tester: "Kim", note: "It broke", withMatch: true, dest: "/out/r.cfreport" }));
    expect(await screen.findByText(/Saved to \/out\/r.cfreport/)).toBeInTheDocument();
  });

  it("says when there is no match to add, and does nothing when no file is chosen", async () => {
    const user = userEvent.setup();
    answers = { get_profile: { name: "" } };
    mockApi.tableMatchView.mockResolvedValue(null);
    mockDialogs.saveReport.mockResolvedValue(null);
    render(<ReportButton game={game} />);
    await user.click(screen.getByRole("button", { name: "Report" }));
    expect(await screen.findByText(/the report has no replay/)).toBeInTheDocument();
    await user.type(screen.getByLabelText("What happened?"), "Idea");
    await user.click(screen.getByRole("button", { name: "Save report…" }));
    expect(invoke).not.toHaveBeenCalledWith("write_tester_report", expect.anything());
    expect(screen.getByRole("dialog")).toBeInTheDocument();
  });
});
