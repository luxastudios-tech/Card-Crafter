import { useCallback, useEffect, useState } from "react";
import { HashRouter, NavLink, Navigate, Route, Routes, useLocation } from "react-router-dom";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { Notice } from "./components/ui";
import { NAV_GROUPS, NAV_ITEMS, type NavItem } from "./nav";
import { Icon } from "./components/icons";
import { api, errorMessage } from "./api/client";
import type { Theme } from "./api/types";
import { CardEditor } from "./routes/CardEditor";
import { Cards } from "./routes/Cards";
import { CardTrash } from "./routes/CardTrash";
import { CardGenerator } from "./routes/CardGenerator";
import { CardPacks } from "./routes/CardPacks";
import { PackGenerator } from "./routes/PackGenerator";
import { Dashboard } from "./routes/Dashboard";
import { DesignCheck } from "./routes/DesignCheck";
import { DeckBuilder } from "./routes/DeckBuilder";
import { Effects } from "./routes/Effects";
import { Addons } from "./routes/Addons";
import { AiOpponents } from "./routes/AiOpponents";
import { AiOpponentEditor } from "./routes/AiOpponentEditor";
import { CardTests } from "./routes/CardTests";
import { AutoTextKeeper } from "./cards/AutoTextFields";
import { CardTestCount, CardTestWatcher } from "./cardtests/CardTestWatcher";
import { TesterReports } from "./routes/TesterReports";
import { ScenarioEditor } from "./routes/ScenarioEditor";
import { Scenarios } from "./routes/Scenarios";
import { ExportAddon } from "./routes/ExportAddon";
import { Publish } from "./routes/Publish";
import { Rulebook } from "./routes/Rulebook";
import { TestBench } from "./routes/TestBench";
import { Rewards } from "./routes/Rewards";
import { Campaigns } from "./routes/Campaigns";
import { Events } from "./routes/Events";
import { PlayerTerms } from "./routes/PlayerTerms";
import { LiveUpdates } from "./routes/LiveUpdates";
import { Shop } from "./routes/Shop";
import { Themes } from "./routes/Themes";
import { PackTest } from "./routes/PackTest";
import { LimitedTest } from "./routes/LimitedTest";
import { GameTable } from "./routes/GameTable";
import { TableDesigner } from "./routes/TableDesigner";
import { FrontEndStudio } from "./routes/FrontEndStudio";
import { GameSetup } from "./routes/GameSetup";
import { Home } from "./routes/Home";
import { ProjectWorkspace } from "./routes/ProjectWorkspace";
import { Popups } from "./routes/Popups";
import { Projects } from "./routes/Projects";
import { SetPlanner } from "./routes/SetPlanner";
import { Sales } from "./routes/Sales";
import { Settings } from "./routes/Settings";
import { TemplateDesigner } from "./routes/TemplateDesigner";
import { Templates } from "./routes/Templates";
import { AppProvider, useApp } from "./state/AppContext";
import { TermsGate } from "./terms/Terms";
import { GuidePanel } from "./guide/GuidePanel";
import { HelpPanel, HelpProvider, useHelp } from "./studio/HelpPanel";
import { UndoButtons } from "./studio/UndoButtons";
import { OtherWindows } from "./studio/OtherWindows";
import { QuickOpen } from "./studio/QuickOpen";
import { openWindow } from "./studio/windows";

const QUICK_THEMES: { id: Theme; label: string }[] = [
  { id: "light", label: "Light" },
  { id: "dark", label: "Dark" },
  { id: "homebrew", label: "Homebrew" },
];

function ThemeSwitch() {
  const { config, setConfig } = useApp();
  const current = config?.ui.theme;
  async function pick(theme: Theme) {
    try {
      setConfig(await api.updateSettings({ theme }));
    } catch {
      // Settings › Appearance shows errors; the switch just stays as it was.
    }
  }
  return (
    <div className="theme-switch" role="group" aria-label="Color theme">
      {QUICK_THEMES.map((t) => (
        <button key={t.id} type="button" aria-pressed={current === t.id} onClick={() => void pick(t.id)}>
          {t.label}
        </button>
      ))}
    </div>
  );
}

function NavItemLink({ item }: { item: NavItem }) {
  return (
    <li className={item.under ? "nav-under" : undefined}>
      <NavLink to={item.path} end={item.path === "/"} className={({ isActive }) => `nav-link${isActive ? " active" : ""}`}>
        <Icon name={item.icon} />
        {item.label}
        {item.id === "card-tests" && <CardTestCount />}
      </NavLink>
    </li>
  );
}

/** Opens the screen shown now in a second window. */
function NewWindowButton() {
  const { pathname, search } = useLocation();
  const [error, setError] = useState<string | null>(null);
  return (
    <>
      <button type="button" className="quick-open-button" title="Open this screen in a second window, to work side by side. Ctrl+click opens any link that way." onClick={() => openWindow(pathname + search).then(() => setError(null), (e) => setError(errorMessage(e)))}>
        New window
      </button>
      {error && <Notice kind="error">{error}</Notice>}
    </>
  );
}

function Sidebar({ onQuickOpen }: { onQuickOpen: () => void }) {
  const { project } = useApp();
  const help = useHelp();
  const visible = NAV_ITEMS.filter((item) => item.available && !(item.requiresProject && !project));
  return (
    <nav className="sidebar" aria-label="Main">
      <div className="brand">
        <span className="brand-mark">
          <Icon name="book" size={24} />
        </span>
        Homebrew
      </div>
      {project && (
        <NavLink to="/projects" className="sidebar-project" title={`${project.summary.path}\nSwitch project`}>
          <span className="sidebar-project-text">
            <small>Open project</small>
            <strong>{project.summary.name}</strong>
            {project.readOnly && <small className="badge warning">Read-only</small>}
          </span>
          <Icon name="swap" />
          <span className="sr-only">, switch project</span>
        </NavLink>
      )}
      <button type="button" className="quick-open-button" onClick={onQuickOpen} title="Find any card, deck, setting or screen">
        Quick open <kbd>Ctrl K</kbd>
      </button>
      {project && <NewWindowButton />}
      {project && !project.readOnly && <UndoButtons key={project.summary.id} />}
      {NAV_GROUPS.map((group) => {
        const items = visible.filter((i) => i.group === group.id);
        if (items.length === 0) return null;
        if (group.id === "end") {
          return (
            <div key={group.id} className="sidebar-end">
              <ThemeSwitch />
              <button type="button" className="help-button" onClick={() => help?.toggle()} aria-expanded={!!help?.open}>
                Help <kbd>F1</kbd>
              </button>
              <ul>
                {items.map((item) => (
                  <NavItemLink key={item.id} item={item} />
                ))}
              </ul>
            </div>
          );
        }
        return (
          <div key={group.id} className="nav-group">
            {group.label && <span className="nav-group-label" id={`nav-${group.id}`}>{group.label}</span>}
            <ul aria-labelledby={group.label ? `nav-${group.id}` : undefined}>
              {items.map((item) => (
                <NavItemLink key={item.id} item={item} />
              ))}
            </ul>
          </div>
        );
      })}
    </nav>
  );
}

function Shell() {
  const { loading, startupError, refresh } = useApp();
  const [quick, setQuick] = useState(false);
  const closeQuick = useCallback(() => setQuick(false), []);
  const ready = !loading && !startupError;
  useEffect(() => {
    if (!ready) return;
    const onKey = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || e.altKey || e.shiftKey || e.key.toLowerCase() !== "k") return;
      e.preventDefault();
      // Not over another dialog: its unsaved work would be left behind it.
      if (!document.querySelector('[aria-modal="true"]')) setQuick(true);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [ready]);
  return (
    <div className="shell">
      <Sidebar onQuickOpen={() => ready && setQuick(true)} />
      {quick && <QuickOpen onClose={closeQuick} />}
      <main className="content">
        {loading && <p className="muted">Loading…</p>}
        {startupError && (
          <Notice kind="error">
            Homebrew could not reach its core: {startupError}{" "}
            <button className="link" onClick={() => void refresh()}>
              Retry
            </button>
          </Notice>
        )}
        {!loading && !startupError && (
          <ErrorBoundary>
            <OtherWindows>
              <Routes>
                <Route path="/" element={<Home />} />
                <Route path="/dashboard" element={<Dashboard />} />
                <Route path="/projects" element={<Projects />} />
                <Route path="/project" element={<ProjectWorkspace />} />
                <Route path="/setup" element={<GameSetup />} />
                <Route path="/cards" element={<Cards />} />
                <Route path="/cards/new" element={<CardEditor />} />
                <Route path="/cards/trash" element={<CardTrash />} />
                <Route path="/cards/generate" element={<CardGenerator />} />
                <Route path="/set-plan" element={<SetPlanner />} />
                <Route path="/cards/:id" element={<CardEditor />} />
                <Route path="/templates" element={<Templates />} />
                <Route path="/templates/:id" element={<TemplateDesigner />} />
                <Route path="/design-check" element={<DesignCheck />} />
                <Route path="/effects" element={<Effects />} />
                <Route path="/packs" element={<CardPacks />} />
                <Route path="/packs/generate" element={<PackGenerator />} />
                <Route path="/decks" element={<DeckBuilder />} />
                <Route path="/decks/:id" element={<DeckBuilder />} />
                <Route path="/opponents" element={<AiOpponents />} />
                <Route path="/opponents/:id" element={<AiOpponentEditor />} />
                <Route path="/scenarios" element={<Scenarios />} />
                <Route path="/scenarios/:id" element={<ScenarioEditor />} />
                <Route path="/card-tests" element={<CardTests />} />
                <Route path="/reports" element={<TesterReports />} />
                <Route path="/addons" element={<Addons />} />
                <Route path="/addons/export" element={<ExportAddon />} />
                <Route path="/bench" element={<TestBench />} />
                <Route path="/rewards" element={<Rewards />} />
                <Route path="/shop" element={<Shop />} />
                <Route path="/themes" element={<Themes />} />
                <Route path="/events" element={<Events />} />
                <Route path="/popups" element={<Popups />} />
                <Route path="/campaigns" element={<Campaigns />} />
                <Route path="/pack-test" element={<PackTest />} />
                <Route path="/limited-test" element={<LimitedTest />} />
                <Route path="/game" element={<GameTable />} />
                <Route path="/table-designer" element={<TableDesigner />} />
                <Route path="/front-end" element={<FrontEndStudio />} />
                <Route path="/rulebook" element={<Rulebook />} />
                <Route path="/publish" element={<Publish />} />
                <Route path="/player-terms" element={<PlayerTerms />} />
                <Route path="/sales" element={<Sales />} />
                <Route path="/live-updates" element={<LiveUpdates />} />
                <Route path="/settings" element={<Settings />} />
                <Route path="*" element={<Navigate to="/" replace />} />
              </Routes>
            </OtherWindows>
          </ErrorBoundary>
        )}
      </main>
      {!loading && !startupError && (
        <ErrorBoundary>
          <CardTestWatcher />
          <AutoTextKeeper />
          <GuidePanel />
        </ErrorBoundary>
      )}
      <HelpPanel />
    </div>
  );
}

export function App() {
  return (
    <AppProvider>
      <HashRouter>
        <HelpProvider>
          <TermsGate>
            <Shell />
          </TermsGate>
        </HelpProvider>
      </HashRouter>
    </AppProvider>
  );
}
