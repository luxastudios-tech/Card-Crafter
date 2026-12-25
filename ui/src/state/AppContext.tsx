import { createContext, useCallback, useContext, useEffect, useState, type ReactNode } from "react";
import { api, errorMessage } from "../api/client";
import type { AppConfig, AppInfo, ProjectView } from "../api/types";

interface AppContextValue {
  info: AppInfo | null;
  config: AppConfig | null;
  project: ProjectView | null;
  loading: boolean;
  startupError: string | null;
  setConfig: (c: AppConfig) => void;
  setProject: (p: ProjectView | null) => void;
  refresh: () => Promise<void>;
}

const Ctx = createContext<AppContextValue | null>(null);

export function AppProvider({ children }: { children: ReactNode }) {
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [config, setConfig] = useState<AppConfig | null>(null);
  const [project, setProject] = useState<ProjectView | null>(null);
  const [loading, setLoading] = useState(true);
  const [startupError, setStartupError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    try {
      const [i, c, p] = await Promise.all([api.getAppInfo(), api.getConfig(), api.currentProject()]);
      setInfo(i);
      setConfig(c);
      // The same project stays the same object: screens load again when it
      // changes, which would throw away what is being edited on them.
      setProject((was) => (JSON.stringify(was) === JSON.stringify(p) ? was : p));
      setStartupError(null);
    } catch (e) {
      setStartupError(errorMessage(e));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  useEffect(() => {
    const theme = config?.ui.theme ?? "system";
    document.documentElement.dataset.theme = theme;
  }, [config?.ui.theme]);

  return (
    <Ctx.Provider value={{ info, config, project, loading, startupError, setConfig, setProject, refresh }}>
      {children}
    </Ctx.Provider>
  );
}

export function useApp(): AppContextValue {
  const v = useContext(Ctx);
  if (!v) throw new Error("useApp must be used inside AppProvider");
  return v;
}

/** Like useApp, but null outside the provider (for widgets used in tests). */
export function useOptionalApp(): AppContextValue | null {
  return useContext(Ctx);
}
