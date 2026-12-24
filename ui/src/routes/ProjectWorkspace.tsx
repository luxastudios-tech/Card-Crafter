import { ArtworkEditor } from "../components/ArtworkEditor";
import { CreditsDialog, creditLine } from "../components/CreditsDialog";
import { useCallback, useEffect, useState, type FormEvent } from "react";
import { Navigate } from "react-router-dom";
import { api, assetUrl, errorMessage } from "../api/client";
import { SOUND_EXTENSIONS } from "../components/SoundSelect";
import { previewCue } from "../audio/player";
import { dialogs } from "../api/dialogs";
import { ASSET_KINDS, type Asset, type AssetKind, type BackupEntry, type ScanReport } from "../api/types";
import { ConfirmDialog, Notice, PageHeader, Section, formatBytes, formatDate } from "../components/ui";
import { ReadyPanel } from "../ready/ReadyPanel";
import { useApp } from "../state/AppContext";
import { useUnsaved } from "../studio/unsaved";

const IMAGE_EXT = ["png", "jpg", "jpeg", "webp", "svg"];
const FONT_EXT = ["ttf", "otf", "woff", "woff2"];

export function ProjectWorkspace() {
  const { project, setProject, refresh } = useApp();
  const [error, setError] = useState<string | null>(null);
  const [backedUp, setBackedUp] = useState(0);
  if (!project) return <Navigate to="/projects" replace />;
  const report = project.openReport;

  async function close() {
    await api.closeProject();
    // Without a project this screen sends to the project list by itself.
    setProject(null);
    await refresh();
  }

  async function exportProject() {
    setError(null);
    try {
      const dest = await dialogs.saveProjectArchive(`${project!.summary.name}.cfproj`);
      if (dest) await api.exportProject(dest);
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  return (
    <>
      <PageHeader
        title={project.summary.name}
        subtitle={project.summary.path}
        actions={
          <>
            <button onClick={() => void api.reveal("project").catch((e) => setError(errorMessage(e)))}>Show folder</button>
            <button onClick={() => void exportProject()}>Export…</button>
            <button onClick={() => void close()}>Close project</button>
          </>
        }
      />
      {error && <Notice kind="error">{error}</Notice>}
      {project.readOnly && (
        <Notice kind="warning">
          Opened read-only: {report.readOnlyReason}. Nothing in this project can be changed with this version of Homebrew.
        </Notice>
      )}
      {report.manifestRestoredFromBackup && (
        <Notice kind="warning">project.json was damaged and was restored from project.json.bak.</Notice>
      )}
      {report.database.applied.length > 0 && report.database.fromVersion > 0 && (
        <Notice kind="info">
          The project database was upgraded from schema {report.database.fromVersion} to {report.database.toVersion}. A copy of the old database
          was saved in backups/.
        </Notice>
      )}
      {report.recreatedDirs.length > 0 && <Notice kind="info">Recreated missing folders: {report.recreatedDirs.join(", ")}.</Notice>}
      {report.warnings.map((w, i) => (
        <Notice key={i} kind="warning">
          {w}
        </Notice>
      ))}

      <ReadyPanel onAdded={() => setBackedUp((n) => n + 1)} />
      <DetailsPanel />
      <AssetsPanel />
      <BackupsPanel key={backedUp} />
    </>
  );
}

function DetailsPanel() {
  const { project, setProject, refresh } = useApp();
  const [name, setName] = useState(project!.summary.name);
  const [description, setDescription] = useState(project!.summary.description);
  const [status, setStatus] = useState<{ kind: "success" | "error"; text: string } | null>(null);
  const dirty = name !== project!.summary.name || description !== project!.summary.description;
  useUnsaved(dirty);

  async function save(e: FormEvent) {
    e.preventDefault();
    try {
      setProject(await api.updateProject(name, description));
      await refresh();
      setStatus({ kind: "success", text: "Saved." });
    } catch (err) {
      setStatus({ kind: "error", text: errorMessage(err) });
    }
  }

  return (
    <Section title="Details">
      <form className="stack" onSubmit={(e) => void save(e)}>
        <div className="grid-2">
          <label>
            Name
            <input value={name} onChange={(e) => setName(e.target.value)} disabled={project!.readOnly} maxLength={120} />
          </label>
          <dl className="facts">
            <dt>Project id</dt>
            <dd className="mono">{project!.summary.id}</dd>
            <dt>Created</dt>
            <dd>{formatDate(project!.createdAt)}</dd>
            <dt>Format / schema</dt>
            <dd>
              {project!.formatVersion} / {project!.schemaVersion}
            </dd>
          </dl>
        </div>
        <label>
          Description
          <textarea value={description} onChange={(e) => setDescription(e.target.value)} rows={2} disabled={project!.readOnly} />
        </label>
        {status && <Notice kind={status.kind}>{status.text}</Notice>}
        <div className="actions">
          <button type="submit" className="primary" disabled={!dirty || project!.readOnly}>
            Save details
          </button>
        </div>
      </form>
    </Section>
  );
}

function AssetsPanel() {
  const { project } = useApp();
  const [crediting, setCrediting] = useState(false);
  const [editing, setEditing] = useState<Asset | null>(null);
  const [assets, setAssets] = useState<Asset[]>([]);
  const [kind, setKind] = useState<AssetKind>("artwork");
  const [onConflict, setOnConflict] = useState<"rename" | "cancel">("rename");
  const [results, setResults] = useState<string[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [scan, setScan] = useState<ScanReport | null>(null);
  const [removing, setRemoving] = useState<Asset | null>(null);
  const readOnly = project!.readOnly;

  const load = useCallback(async () => {
    try {
      setAssets(await api.listAssets());
    } catch (e) {
      setError(errorMessage(e));
    }
  }, []);
  useEffect(() => {
    void load();
  }, [load]);

  async function importFiles() {
    setError(null);
    setResults([]);
    try {
      const files = await dialogs.pickFiles("Import assets", kind === "fonts" ? FONT_EXT : kind === "sounds" ? SOUND_EXTENSIONS : kind === "other" ? [...IMAGE_EXT, ...FONT_EXT, ...SOUND_EXTENSIONS] : IMAGE_EXT);
      if (files.length === 0) return;
      const out = await api.importAssets(files, kind, onConflict, false);
      setResults(
        out.map((r) => {
          const file = r.source.split(/[\\/]/).pop();
          if (r.error) return `${file}: ${r.error.message}`;
          if (r.outcome?.status === "duplicate") return `${file}: already in the project as ${r.outcome.existing.relativePath} (not copied again)`;
          return `${file}: imported as ${r.outcome?.status === "imported" ? r.outcome.asset.relativePath : ""}`;
        }),
      );
      await load();
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  async function runScan() {
    setError(null);
    try {
      setScan(await api.scanAssets(true));
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  async function adopt(rel: string) {
    try {
      await api.adoptAsset(rel);
      await load();
      setScan(await api.scanAssets(true));
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  async function confirmRemove() {
    const a = removing!;
    setRemoving(null);
    try {
      await api.removeAsset(a.id, true);
      await load();
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  return (
    <Section
      title={`Assets (${assets.length})`}
      actions={
        <>
          <select aria-label="Asset type" value={kind} onChange={(e) => setKind(e.target.value as AssetKind)} disabled={readOnly}>
            {ASSET_KINDS.map((k) => (
              <option key={k} value={k}>
                {k}
              </option>
            ))}
          </select>
          <select aria-label="If the name already exists" value={onConflict} onChange={(e) => setOnConflict(e.target.value as "rename" | "cancel")} disabled={readOnly}>
            <option value="rename">Keep both if name exists</option>
            <option value="cancel">Skip if name exists</option>
          </select>
          <button className="primary" onClick={() => void importFiles()} disabled={readOnly}>
            Import files…
          </button>
          <button onClick={() => setCrediting(true)} disabled={assets.length === 0}>
            Artist credits
          </button>
          <button onClick={() => void runScan()}>Check files</button>
        </>
      }
    >
      {error && <Notice kind="error">{error}</Notice>}
      {results.length > 0 && (
        <Notice kind="info" onDismiss={() => setResults([])}>
          <ul>
            {results.map((r, i) => (
              <li key={i}>{r}</li>
            ))}
          </ul>
        </Notice>
      )}
      {scan && (
        <Notice kind={scan.missing.length || scan.changed.length ? "warning" : "success"} onDismiss={() => setScan(null)}>
          {scan.missing.length === 0 && scan.changed.length === 0 && scan.untracked.length === 0 && "All asset files are present and unchanged."}
          {scan.missing.length > 0 && <div>Missing files: {scan.missing.map((a) => a.relativePath).join(", ")}</div>}
          {scan.changed.length > 0 && <div>Changed outside Homebrew: {scan.changed.map((a) => a.relativePath).join(", ")}</div>}
          {scan.untracked.length > 0 && (
            <div>
              Files not yet registered:
              <ul>
                {scan.untracked.map((u) => (
                  <li key={u}>
                    {u}{" "}
                    {!readOnly && (
                      <button className="link" onClick={() => void adopt(u)}>
                        Add to project
                      </button>
                    )}
                  </li>
                ))}
              </ul>
            </div>
          )}
        </Notice>
      )}
      {assets.length === 0 ? (
        <p className="muted">No assets yet. Imported files are copied into the project's assets folder; your originals are not moved.</p>
      ) : (
        <ul className="asset-grid" aria-label="Assets">
          {assets.map((a) => (
            <li key={a.id} className="asset-card">
              <div className="asset-thumb">
                {a.mime.startsWith("image/") ? (
                  <img src={assetUrl(a.id)} alt={a.originalFilename} loading="lazy" />
                ) : a.mime.startsWith("audio/") ? (
                  <button type="button" className="asset-play" aria-label={`Play ${a.originalFilename}`} title="Play" onClick={() => previewCue({ assetId: a.id })}>
                    ▶ {a.mime.replace("audio/", "").replace("mpeg", "mp3").toUpperCase()}
                  </button>
                ) : (
                  <span className="muted">{a.mime.replace("font/", "").toUpperCase()}</span>
                )}
              </div>
              <div className="small" title={a.relativePath}>
                <strong>{a.relativePath.split("/").pop()}</strong>
                <div className="muted">
                  {a.kind} · {formatBytes(a.sizeBytes)}
                </div>
                {a.credit && <div className="muted">{creditLine(a.credit) || a.credit.source}</div>}
              </div>
              {!readOnly && (
                <div className="row">
                  {a.mime.startsWith("image/") && (
                    <button className="link nowrap" aria-label={`Touch up ${a.originalFilename}`} onClick={() => setEditing(a)}>
                      Touch up…
                    </button>
                  )}
                  <button className="link danger-text" onClick={() => setRemoving(a)}>
                    Remove
                  </button>
                </div>
              )}
            </li>
          ))}
        </ul>
      )}
      {editing && (
        <ArtworkEditor
          asset={editing}
          assets={assets}
          offerSwitch
          onClose={() => setEditing(null)}
          onSaved={(r) => {
            setEditing(null);
            setResults([`Saved as ${r.asset.relativePath}.${r.switched ? ` ${r.switched} card${r.switched === 1 ? " uses" : "s use"} it now.` : ""}`]);
            void load();
          }}
        />
      )}
      {crediting && <CreditsDialog assets={assets} readOnly={readOnly} onClose={() => setCrediting(false)} onChanged={load} />}
      {removing && (
        <ConfirmDialog
          title="Remove asset?"
          message={
            <p>
              <strong>{removing.relativePath}</strong> will be removed from the project. The file is moved to <code>backups/trash/</code>, not deleted.
            </p>
          }
          confirmLabel="Remove"
          danger
          onConfirm={() => void confirmRemove()}
          onCancel={() => setRemoving(null)}
        />
      )}
    </Section>
  );
}

function BackupsPanel() {
  const { project, setProject } = useApp();
  const [backups, setBackups] = useState<BackupEntry[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [restoring, setRestoring] = useState<BackupEntry | null>(null);
  const [message, setMessage] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      setBackups(await api.listBackups());
    } catch (e) {
      setError(errorMessage(e));
    }
  }, []);
  useEffect(() => {
    void load();
  }, [load]);

  async function backupNow() {
    try {
      await api.createBackup();
      setMessage("Backup created.");
      await load();
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  async function confirmRestore() {
    const b = restoring!;
    setRestoring(null);
    try {
      setProject(await api.restoreBackup(b.path, true));
      setMessage(`Restored from ${b.name}. The previous state was saved as a pre-restore backup.`);
      await load();
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  const restorable = (b: BackupEntry) => b.kind === "auto" || b.kind === "manual" || b.name.startsWith("pre-restore");

  return (
    <Section
      title="Backups"
      actions={
        <button onClick={() => void backupNow()} disabled={project!.readOnly}>
          Back up now
        </button>
      }
    >
      {error && <Notice kind="error">{error}</Notice>}
      {message && (
        <Notice kind="success" onDismiss={() => setMessage(null)}>
          {message}
        </Notice>
      )}
      {backups.length === 0 ? (
        <p className="muted">No backups yet.</p>
      ) : (
        <ul className="list" aria-label="Backups">
          {backups.slice(0, 20).map((b) => (
            <li key={b.path} className="list-row">
              <span className="mono small">{b.name}</span>
              {restorable(b) && !project!.readOnly && <button onClick={() => setRestoring(b)}>Restore…</button>}
            </li>
          ))}
        </ul>
      )}
      {restoring && (
        <ConfirmDialog
          title="Restore this backup?"
          message={
            <p>
              The project's database and project.json will be replaced with <strong>{restoring.name}</strong>. Your current data is saved first as a
              pre-restore backup, so you can undo this.
            </p>
          }
          confirmLabel="Restore"
          danger
          onConfirm={() => void confirmRestore()}
          onCancel={() => setRestoring(null)}
        />
      )}
    </Section>
  );
}
