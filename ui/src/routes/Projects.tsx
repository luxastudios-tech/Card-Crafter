import { useCallback, useEffect, useState, type FormEvent } from "react";
import { useNavigate, useSearchParams } from "react-router-dom";
import { api, errorMessage } from "../api/client";
import { dialogs } from "../api/dialogs";
import type { AddonReport, LibraryEntry, ListedProject, ValidationReport } from "../api/types";
import { AddonDetails } from "../addons/AddonDetails";
import { Modal, Notice, PageHeader, Section, formatDate } from "../components/ui";
import { KitPicker } from "../projects/KitPicker";
import { kitsApi } from "../projects/kits";
import { readyApi, readyChoice } from "../ready/api";
import { useApp } from "../state/AppContext";

export function Projects() {
  const { config, project, setProject, refresh } = useApp();
  const navigate = useNavigate();
  const [params, setParams] = useSearchParams();
  const [projects, setProjects] = useState<ListedProject[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [creating, setCreating] = useState(params.get("new") === "1");
  const [duplicating, setDuplicating] = useState<ListedProject | null>(null);
  const [report, setReport] = useState<ValidationReport | null>(null);

  const load = useCallback(async () => {
    try {
      setProjects(await api.listProjects());
    } catch (e) {
      setError(errorMessage(e));
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  async function run(action: () => Promise<void>) {
    setError(null);
    setMessage(null);
    try {
      await action();
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  const open = (path: string) =>
    run(async () => {
      setProject(await api.openProject(path));
      await refresh();
      navigate("/project");
    });

  const openOther = () =>
    run(async () => {
      const folder = await dialogs.pickFolder("Open a Homebrew project folder");
      if (folder) await open(folder);
    });

  const importArchive = () =>
    run(async () => {
      const file = await dialogs.pickProjectArchive();
      if (!file) return;
      const s = await api.importProject(file);
      setMessage(`Imported "${s.name}".`);
      await load();
    });

  return (
    <>
      <PageHeader
        title="Projects"
        subtitle={config ? <>Stored in {config.projectsDirectory}</> : undefined}
        actions={
          <>
            <button className="primary" onClick={() => setCreating(true)}>
              New project
            </button>
            <button onClick={() => void openOther()}>Open folder…</button>
            <button onClick={() => void importArchive()}>Import .cfproj…</button>
          </>
        }
      />
      {error && <Notice kind="error">{error}</Notice>}
      {message && <Notice kind="success">{message}</Notice>}

      <Section title="Your projects" actions={<button onClick={() => void load()}>Refresh</button>}>
        {projects === null ? (
          <p className="muted">Loading…</p>
        ) : projects.length === 0 ? (
          <p className="muted">No projects yet. Create one to get started.</p>
        ) : (
          <ul className="list" aria-label="Projects">
            {projects.map((p) => (
              <li key={p.path} className="list-row">
                <div>
                  <strong>{p.summary?.name ?? p.path.split(/[\\/]/).pop()}</strong>
                  {project?.summary.path === p.path && <span className="badge">Open</span>}
                  {p.summary ? (
                    <div className="muted small">
                      {p.summary.description || "No description"} · modified {formatDate(p.summary.modifiedAt)}
                    </div>
                  ) : (
                    <div className="error small">Cannot be read: {p.error}</div>
                  )}
                </div>
                <div className="actions">
                  <button onClick={() => void open(p.path)} disabled={!p.summary}>
                    Open
                  </button>
                  <button onClick={() => setDuplicating(p)} disabled={!p.summary}>
                    Duplicate
                  </button>
                  <button onClick={() => void run(async () => setReport(await api.validateProject(p.path)))}>Check</button>
                </div>
              </li>
            ))}
          </ul>
        )}
      </Section>

      {creating && (
        <CreateProjectModal
          onClose={() => {
            setCreating(false);
            if (params.has("new")) setParams({});
          }}
          onCreated={async () => {
            setCreating(false);
            await refresh();
            navigate("/project");
          }}
        />
      )}
      {duplicating?.summary && (
        <DuplicateModal
          source={duplicating}
          onClose={() => setDuplicating(null)}
          onDone={async (name) => {
            setDuplicating(null);
            setMessage(`Created "${name}".`);
            await load();
          }}
        />
      )}
      {report && <ValidationModal report={report} onClose={() => setReport(null)} />}
    </>
  );
}

function CreateProjectModal({ onClose, onCreated }: { onClose: () => void; onCreated: () => Promise<void> }) {
  const { setProject } = useApp();
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [includeDemo, setIncludeDemo] = useState(true);
  const [readyMade, setReadyMade] = useState(readyChoice.get);
  const [kit, setKit] = useState("");
  const [addon, setAddon] = useState<{ path: string; report: AddonReport } | null>(null);
  const [includeCards, setIncludeCards] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [games, setGames] = useState<LibraryEntry[]>([]);

  useEffect(() => {
    let live = true;
    (async () => {
      try {
        const lib = await api.addonLibrary();
        if (live) setGames(lib.entries.filter((e) => e.status === "valid" && e.manifest?.type === "game"));
      } catch {
        // The library is a convenience; without it, a file can still be chosen.
      }
    })();
    return () => {
      live = false;
    };
  }, []);

  async function chooseAddon(fromLibrary?: string) {
    setError(null);
    const path = fromLibrary ?? (await dialogs.pickAddon());
    if (!path) return;
    try {
      const report = await api.inspectAddon(path);
      setAddon({ path, report });
      if (!name.trim() && report.manifest) setName(report.manifest.name);
    } catch (err) {
      setError(errorMessage(err));
    }
  }
  const addonProblem =
    addon &&
    (addon.report.status !== "valid"
      ? "This addon cannot be installed."
      : addon.report.manifest?.type !== "game"
        ? "This is a content pack. Start from a game addon, then install packs from the Addons screen."
        : null);

  async function submit(e: FormEvent) {
    e.preventDefault();
    if (!name.trim()) {
      setError("Give your project a name.");
      return;
    }
    setBusy(true);
    try {
      if (addon) {
        const r = await api.createProjectFromAddon(name.trim(), description.trim(), addon.path, {
          includeCards,
          rules: "keep",
          names: {},
          confirmed: false,
        });
        setProject(r.project);
      } else if (kit) {
        readyChoice.set(readyMade);
        setProject(await kitsApi.create(name.trim(), description.trim(), kit, readyMade));
      } else if (includeDemo) {
        readyChoice.set(readyMade);
        setProject(await (readyMade ? readyApi.create(name.trim(), description.trim()) : api.createProject(name.trim(), description.trim(), true)));
      } else {
        setProject(await api.createProject(name.trim(), description.trim(), false));
      }
      await onCreated();
    } catch (err) {
      setError(errorMessage(err));
      setBusy(false);
    }
  }

  return (
    <Modal title="New project" onClose={onClose}>
      <form onSubmit={(e) => void submit(e)} className="stack">
        <label>
          Name
          <input value={name} onChange={(e) => setName(e.target.value)} maxLength={120} placeholder="My Card Game" />
        </label>
        <label>
          Description <span className="muted">(optional)</span>
          <textarea value={description} onChange={(e) => setDescription(e.target.value)} rows={3} />
        </label>
        {addon ? (
          <div className="panel stack">
            <AddonDetails report={addon.report} />
            {addonProblem && <Notice kind="error">{addonProblem}</Notice>}
            {(addon.report.counts.cards ?? 0) > 0 && (
              <label className="check">
                <input type="checkbox" checked={includeCards} onChange={(e) => setIncludeCards(e.target.checked)} />
                Include the addon's sample cards
              </label>
            )}
            <button type="button" className="link" onClick={() => setAddon(null)}>
              Start without an addon instead
            </button>
          </div>
        ) : (
          <>
            <KitPicker value={kit} onChange={setKit} whole={readyMade} onWhole={setReadyMade} />
            {!kit && (
              <label className="check">
                <input type="checkbox" checked={includeDemo} onChange={(e) => setIncludeDemo(e.target.checked)} />
                Include demo content (example card types, elements, rules, cards and a ready-made deck for every element, all of which you can edit, keep or remove)
              </label>
            )}
            {!kit && includeDemo && (
              <label className="check sub">
                <input type="checkbox" checked={readyMade} onChange={(e) => setReadyMade(e.target.checked)} />
                Set up a whole game around it (a front end, card packs, a shop, a campaign, rewards and events)
              </label>
            )}
            <button type="button" onClick={() => void chooseAddon()}>
              Start from an addon…
            </button>
            {games.length > 0 && (
              <label>
                Or start from a game addon in your library
                <select value="" onChange={(e) => e.target.value && void chooseAddon(e.target.value)} aria-label="Game addon from the library">
                  <option value="">Choose…</option>
                  {games.map((g) => (
                    <option key={g.path} value={g.path}>
                      {g.manifest!.name} {g.manifest!.version}
                    </option>
                  ))}
                </select>
              </label>
            )}
          </>
        )}
        {error && <Notice kind="error">{error}</Notice>}
        <div className="modal-actions">
          <button type="button" onClick={onClose}>
            Cancel
          </button>
          <button type="submit" className="primary" disabled={busy || !!addonProblem}>
            {busy ? "Creating…" : "Create project"}
          </button>
        </div>
      </form>
    </Modal>
  );
}

function DuplicateModal({ source, onClose, onDone }: { source: ListedProject; onClose: () => void; onDone: (name: string) => Promise<void> }) {
  const [name, setName] = useState(`${source.summary!.name} (copy)`);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  async function submit(e: FormEvent) {
    e.preventDefault();
    setBusy(true);
    try {
      const s = await api.duplicateProject(source.path, name.trim());
      await onDone(s.name);
    } catch (err) {
      setError(errorMessage(err));
      setBusy(false);
    }
  }
  return (
    <Modal title={`Duplicate "${source.summary!.name}"`} onClose={onClose}>
      <form onSubmit={(e) => void submit(e)} className="stack">
        <p className="muted">The copy gets its own id, database and folder. The original is not changed.</p>
        <label>
          Name of the copy
          <input value={name} onChange={(e) => setName(e.target.value)} maxLength={120} />
        </label>
        {error && <Notice kind="error">{error}</Notice>}
        <div className="modal-actions">
          <button type="button" onClick={onClose}>
            Cancel
          </button>
          <button type="submit" className="primary" disabled={busy || !name.trim()}>
            Duplicate
          </button>
        </div>
      </form>
    </Modal>
  );
}

function ValidationModal({ report, onClose }: { report: ValidationReport; onClose: () => void }) {
  return (
    <Modal title={report.ok ? "Project looks healthy" : "Problems found"} onClose={onClose}>
      <p className="muted small">{report.path}</p>
      {report.findings.length === 0 ? (
        <p>No problems found.</p>
      ) : (
        <ul>
          {report.findings.map((f, i) => (
            <li key={i} className={f.severity === "error" ? "error" : "warning-text"}>
              {f.severity === "error" ? "Error" : "Warning"}: {f.message}
            </li>
          ))}
        </ul>
      )}
      <div className="modal-actions">
        <button className="primary" onClick={onClose}>
          Close
        </button>
      </div>
    </Modal>
  );
}
