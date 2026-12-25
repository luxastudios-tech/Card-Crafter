import { act, render, screen } from "@testing-library/react";
import { useEffect } from "react";
import { expect, it, vi } from "vitest";
import { config, info, projectView } from "./test/fixtures";

const mockApi = vi.hoisted(() => ({ getAppInfo: vi.fn(), getConfig: vi.fn(), currentProject: vi.fn() }));
vi.mock("./api/client", async (orig) => ({ ...(await orig<typeof import("./api/client")>()), api: mockApi }));

import { AppProvider, useApp } from "./state/AppContext";

it("does not load a screen again when the project is only read again", async () => {
  mockApi.getAppInfo.mockResolvedValue(info);
  mockApi.getConfig.mockResolvedValue(config);
  mockApi.currentProject.mockImplementation(async () => structuredClone(projectView));
  const loads = vi.fn();
  let again = async () => {};
  function Screen() {
    const { project, refresh } = useApp();
    again = refresh;
    useEffect(() => {
      if (project) loads(project.summary.name);
    }, [project]);
    return <p>{project?.summary.name}</p>;
  }
  render(
    <AppProvider>
      <Screen />
    </AppProvider>,
  );
  await screen.findByText(projectView.summary.name);
  await act(() => again());
  expect(loads).toHaveBeenCalledTimes(1);
  // A real change still arrives.
  mockApi.currentProject.mockResolvedValue({ ...projectView, summary: { ...projectView.summary, name: "Renamed" } });
  await act(() => again());
  expect(await screen.findByText("Renamed")).toBeInTheDocument();
  expect(loads).toHaveBeenCalledTimes(2);
});
