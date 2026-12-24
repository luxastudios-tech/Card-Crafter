import { useState } from "react";
import { useNavigate } from "react-router-dom";
import { api, errorMessage } from "../api/client";
import type { RecentProject } from "../api/types";
import { Notice, PageHeader, Section, formatDate } from "../components/ui";
import { useApp } from "../state/AppContext";
import { FirstGame } from "../ready/FirstGame";
import { GuideInvite, GuideReopenButton } from "../guide/GuideInvite";

export function Home() {
  const { info, config, project, setProject, setConfig } = useApp();
  const navigate = useNavigate();
  const [error, setError] = useState<string | null>(null);
  const [dismissed, setDismissed] = useState(false);

  async function openRecent(r: RecentProject) {
    setError(null);
    try {
      setProject(await api.openProject(r.path));
      navigate("/project");
    } catch (e) {
      setError(`Could not open "${r.name}": ${errorMessage(e)}`);
    }
  }

  async function forget(r: RecentProject) {
    setConfig(await api.removeRecent(r.id));
  }

  const notices = info?.startupNotices.filter((n) => n.kind !== "created_defaults") ?? [];

  return (
    <>
      <PageHeader title="Welcome to Homebrew" subtitle="Create, organise and test your own trading card games." />
      {!dismissed && notices.length > 0 && (
        <Notice kind="warning" onDismiss={() => setDismissed(true)}>
          <strong>Settings were repaired at startup.</strong>
          <ul>
            {notices.map((n, i) => (
              <li key={i}>{n.message}</li>
            ))}
          </ul>
        </Notice>
      )}
      {error && <Notice kind="error">{error}</Notice>}
      <GuideInvite />

      <div className="grid-2">
        <Section title={project ? "Continue working" : "Get started"}>
          {project ? (
            <div className="stack">
              <p>
                <strong>{project.summary.name}</strong> is open.
              </p>
              <div className="actions">
                <button className="primary" onClick={() => navigate("/project")}>
                  Go to project
                </button>
                <GuideReopenButton className="link" />
              </div>
            </div>
          ) : (
            <div className="stack">
              <p className="muted">Each game lives in its own project folder with its own database and assets.</p>
              <div className="actions">
                <button className="primary" onClick={() => navigate("/projects?new=1")}>
                  New project
                </button>
                <button onClick={() => navigate("/projects")}>Browse projects</button>
                <GuideReopenButton className="link" />
              </div>
            </div>
          )}
        </Section>

        <Section title="Recent projects">
          <FirstGame />
          {!config || config.recentProjects.length === 0 ? (
            <p className="muted">Projects you open will appear here.</p>
          ) : (
            <ul className="list" aria-label="Recent projects">
              {config.recentProjects.map((r) => (
                <li key={r.id} className="list-row">
                  <div>
                    <strong>{r.name}</strong>
                    <div className="muted small" title={r.path}>
                      Opened {formatDate(r.openedAt)}
                    </div>
                  </div>
                  <div className="actions">
                    <button onClick={() => void openRecent(r)}>Open</button>
                    <button className="link" onClick={() => void forget(r)} title="Remove from this list (the project itself is not touched)">
                      Remove from list
                    </button>
                  </div>
                </li>
              ))}
            </ul>
          )}
        </Section>
      </div>
      {info && (
        <p className="muted small footer-info">
          Homebrew {info.version} · project format {info.projectFormatVersion} · database schema {info.databaseSchemaVersion} · scripting API{" "}
          {info.scriptingApiVersion} · works fully offline
        </p>
      )}
    </>
  );
}
