import { HashRouter, NavLink, Navigate, Route, Routes } from "react-router-dom";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { Notice } from "./components/ui";
import { NAV_ITEMS } from "./nav";
import { CardEditor } from "./routes/CardEditor";
import { Cards } from "./routes/Cards";
import { CardTrash } from "./routes/CardTrash";
import { CardGenerator } from "./routes/CardGenerator";
import { CardPacks } from "./routes/CardPacks";
import { DeckBuilder } from "./routes/DeckBuilder";
import { Effects } from "./routes/Effects";
import { Addons } from "./routes/Addons";
import { AiOpponents } from "./routes/AiOpponents";
import { AiOpponentEditor } from "./routes/AiOpponentEditor";
import { ExportAddon } from "./routes/ExportAddon";
import { Publish } from "./routes/Publish";
import { TestBench } from "./routes/TestBench";
import { PackTest } from "./routes/PackTest";
import { LimitedTest } from "./routes/LimitedTest";
import { GameTable } from "./routes/GameTable";
import { TableDesigner } from "./routes/TableDesigner";
import { FrontEndStudio } from "./routes/FrontEndStudio";
import { GameSetup } from "./routes/GameSetup";
import { Home } from "./routes/Home";
import { ProjectWorkspace } from "./routes/ProjectWorkspace";
import { Projects } from "./routes/Projects";
import { Settings } from "./routes/Settings";
import { TemplateDesigner } from "./routes/TemplateDesigner";
import { Templates } from "./routes/Templates";
import { AppProvider, useApp } from "./state/AppContext";
import { GuidePanel } from "./guide/GuidePanel";

function Sidebar() {
  const { project } = useApp();
  return (
    <nav className="sidebar" aria-label="Main">
      <div className="brand">
        <span className="brand-mark" aria-hidden>
          ◆
        </span>
        CardForge
      </div>
      <ul>
        {NAV_ITEMS.map((item) => {
          const blockedByProject = item.requiresProject && !project;
          if (!item.available) {
            return (
              <li key={item.id}>
                <span className="nav-link disabled" title={`Planned for Phase ${item.phase}`} aria-disabled="true">
                  {item.label}
                  <small>Phase {item.phase}</small>
                </span>
              </li>
            );
          }
          if (blockedByProject) return null;
          return (
            <li key={item.id}>
              <NavLink to={item.path} end={item.path === "/"} className={({ isActive }) => `nav-link${isActive ? " active" : ""}`}>
                {item.label}
              </NavLink>
            </li>
          );
        })}
      </ul>
      {project && (
        <div className="sidebar-project" title={project.summary.path}>
          <small className="muted">Open project</small>
          <strong>{project.summary.name}</strong>
          {project.readOnly && <small className="badge warning">Read-only</small>}
        </div>
      )}
    </nav>
  );
}

function Shell() {
  const { loading, startupError, refresh } = useApp();
  return (
    <div className="shell">
      <Sidebar />
      <main className="content">
        {loading && <p className="muted">Loading…</p>}
        {startupError && (
          <Notice kind="error">
            CardForge could not reach its core: {startupError}{" "}
            <button className="link" onClick={() => void refresh()}>
              Retry
            </button>
          </Notice>
        )}
        {!loading && !startupError && (
          <ErrorBoundary>
            <Routes>
              <Route path="/" element={<Home />} />
              <Route path="/projects" element={<Projects />} />
              <Route path="/project" element={<ProjectWorkspace />} />
              <Route path="/setup" element={<GameSetup />} />
              <Route path="/cards" element={<Cards />} />
              <Route path="/cards/new" element={<CardEditor />} />
              <Route path="/cards/trash" element={<CardTrash />} />
              <Route path="/cards/generate" element={<CardGenerator />} />
              <Route path="/cards/:id" element={<CardEditor />} />
              <Route path="/templates" element={<Templates />} />
              <Route path="/templates/:id" element={<TemplateDesigner />} />
              <Route path="/effects" element={<Effects />} />
              <Route path="/packs" element={<CardPacks />} />
              <Route path="/decks" element={<DeckBuilder />} />
              <Route path="/decks/:id" element={<DeckBuilder />} />
              <Route path="/opponents" element={<AiOpponents />} />
              <Route path="/opponents/:id" element={<AiOpponentEditor />} />
              <Route path="/addons" element={<Addons />} />
              <Route path="/addons/export" element={<ExportAddon />} />
              <Route path="/bench" element={<TestBench />} />
              <Route path="/pack-test" element={<PackTest />} />
              <Route path="/limited-test" element={<LimitedTest />} />
              <Route path="/game" element={<GameTable />} />
              <Route path="/table-designer" element={<TableDesigner />} />
              <Route path="/front-end" element={<FrontEndStudio />} />
              <Route path="/publish" element={<Publish />} />
              <Route path="/settings" element={<Settings />} />
              <Route path="*" element={<Navigate to="/" replace />} />
            </Routes>
          </ErrorBoundary>
        )}
      </main>
      {!loading && !startupError && (
        <ErrorBoundary>
          <GuidePanel />
        </ErrorBoundary>
      )}
    </div>
  );
}

export function App() {
  return (
    <AppProvider>
      <HashRouter>
        <Shell />
      </HashRouter>
    </AppProvider>
  );
}
