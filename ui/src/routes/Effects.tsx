// The Effects screen: every effect the editors offer, effects that cannot
// be used and why, and the custom effects this project depends on.
import { useCallback, useEffect, useState } from "react";
import { Navigate } from "react-router-dom";
import { api, errorMessage } from "../api/client";
import type { DiscoveredEffect, EffectRegistry, EffectReport, LibraryEffect, SetupSnapshot } from "../api/types";
import { Notice, PageHeader, Section } from "../components/ui";
import { AbilityCheckerSection } from "../effects/checker";
import { reloadEffectLibrary, SOURCE_LABELS, useEffectLibrary } from "../effects/library";
import { keptWork, LuaEditor, NewEffectDialog, startWork, type Work } from "../effects/LuaEditor";
import { rulesApi } from "../effects/rulesApi";
import { SharedAbilitiesSection } from "../effects/shared";
import { useApp } from "../state/AppContext";

const TARGET_LABELS: Record<LibraryEffect["targets"], string> = {
  cards: "Cards",
  players: "Players",
  cardsOrPlayers: "Cards or players",
  none: "Nothing",
};

const KIND_LABELS: Record<LibraryEffect["kind"], string> = {
  action: "Action (ability step)",
  condition: "Condition (requirements and conditions)",
  payment: "Payment (element costs)",
};

function EffectRow({ e, onCopy, onOpen, busy }: { e: LibraryEffect; onCopy?: () => void; onOpen?: () => void; busy: boolean }) {
  const [open, setOpen] = useState(false);
  return (
    <li className="effect-row">
      <div className="row wrap">
        <button type="button" className="link" aria-expanded={open} onClick={() => setOpen(!open)}>
          {open ? "▾" : "▸"} <strong>{e.name}</strong>
        </button>
        <span className="muted small mono">{e.id}</span>
        <span className="badge">{SOURCE_LABELS[e.source]}</span>
        {e.kind !== "action" && <span className="badge">{e.kind}</span>}
        {onOpen && (
          <button type="button" disabled={busy} onClick={onOpen}>
            Open in the editor
          </button>
        )}
        {onCopy && (
          <button type="button" disabled={busy} onClick={onCopy}>
            Copy into project
          </button>
        )}
      </div>
      <p className="small">{e.description || <span className="muted">No description.</span>}</p>
      {open && (
        <div className="small">
          <p className="muted">
            Version {e.version}
            {e.author ? ` · by ${e.author}` : ""} · {KIND_LABELS[e.kind]} · acts on: {TARGET_LABELS[e.targets]}
            {e.modifier ? " · can be ongoing" : ""}
          </p>
          {e.params.length === 0 ? (
            <p className="muted">No settings.</p>
          ) : (
            <table className="table">
              <thead>
                <tr>
                  <th>Setting</th>
                  <th>Kind</th>
                  <th>Required</th>
                  <th>Default</th>
                </tr>
              </thead>
              <tbody>
                {e.params.map((p) => (
                  <tr key={p.key}>
                    <td>
                      {p.label} <span className="muted mono">{p.key}</span>
                      {p.description && <div className="muted">{p.description}</div>}
                    </td>
                    <td>
                      {p.kind}
                      {p.options?.length ? `: ${p.options.join(", ")}` : ""}
                      {p.min !== undefined ? ` (min ${p.min})` : ""}
                      {p.max !== undefined ? ` (max ${p.max})` : ""}
                    </td>
                    <td>{p.required ? "Yes" : "No"}</td>
                    <td className="mono">{p.default === undefined ? "" : JSON.stringify(p.default)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </div>
      )}
    </li>
  );
}

export function Effects() {
  const { project } = useApp();
  const lib = useEffectLibrary();
  const [registry, setRegistry] = useState<EffectRegistry | null>(null);
  const [report, setReport] = useState<EffectReport | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [filter, setFilter] = useState("");
  const [snap, setSnap] = useState<SetupSnapshot | null>(null);
  const [starting, setStarting] = useState(false);
  const projectId = project?.summary.id ?? "";
  const [work, setWork] = useState<Work | null>(() => keptWork(projectId));

  const load = useCallback(async () => {
    setError(null);
    try {
      const [reg, rep] = await Promise.all([api.discoverEffects(), api.customEffectReport()]);
      setRegistry(reg);
      setReport(rep);
    } catch (e) {
      setError(errorMessage(e));
    }
  }, []);
  useEffect(() => {
    void load();
  }, [load]);

  useEffect(() => {
    if (projectId) api.getSetup().then(setSnap, (e) => setError(errorMessage(e)));
  }, [projectId]);

  if (!project) return <Navigate to="/projects" replace />;

  const reload = async () => {
    setMessage(null);
    reloadEffectLibrary();
    await load();
    setMessage("Effects reloaded.");
  };

  const accept = async (id: string) => {
    setBusy(true);
    try {
      setReport(await api.acceptEffectVersions([id]));
      setMessage(`Accepted the installed version of ${id}.`);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const copy = async (folder: string, name: string) => {
    setBusy(true);
    try {
      const dest = await api.copyEffectIntoProject(folder);
      reloadEffectLibrary();
      await load();
      setMessage(`${name} was copied into the project (${dest}). The project now carries it when shared.`);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const open = async (folder: string) => {
    setBusy(true);
    setError(null);
    try {
      const draft = await rulesApi.openEffect(folder);
      setWork({ draft, manifest: draft.manifest, code: draft.code, inProject: draft.place === "project" });
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  const taken = (registry?.effects ?? []).flatMap((d) => (d.id ? [d.id] : []));
  const installed = (id: string): DiscoveredEffect | undefined => registry?.effects.find((d) => d.active && d.id === id);

  if (work && snap) {
    return (
      <LuaEditor
        projectId={projectId}
        start={work}
        snap={snap}
        taken={taken}
        onSaved={() => void load()}
        onClose={() => {
          setWork(null);
          setMessage(null);
        }}
      />
    );
  }

  const folderOf = (id: string) => registry?.effects.find((d) => d.active && d.id === id && d.source === "custom")?.folder;
  const broken = (registry?.effects ?? []).filter((d) => d.status !== "valid");
  const q = filter.trim().toLowerCase();
  const shown = lib.effects.filter((e) => !q || e.name.toLowerCase().includes(q) || e.id.includes(q) || e.description.toLowerCase().includes(q));
  const warnings = report?.warnings ?? [];
  const versionIds = [...new Set(warnings.filter((w) => w.message.includes("accept the new version")).map((w) => w.effectId))];

  return (
    <>
      <PageHeader
        title="Effects"
        subtitle="Built-in effects and Lua effects you can use in abilities, requirements and payments."
        actions={
          <>
            <button onClick={() => void api.reveal("customEffects")}>Show CustomEffects folder</button>
            <button onClick={() => void reload()}>Reload</button>
            <button className="primary" onClick={() => setStarting(true)}>
              New Lua effect
            </button>
          </>
        }
      />
      {error && (
        <Notice kind="error" onDismiss={() => setError(null)}>
          {error}
        </Notice>
      )}
      {message && (
        <Notice kind="success" onDismiss={() => setMessage(null)}>
          {message}
        </Notice>
      )}
      {lib.error && <Notice kind="error">Effects could not be loaded: {lib.error}</Notice>}

      <Section title="Custom effects this project uses">
        {!report ? (
          <p className="muted">Checking…</p>
        ) : report.dependencies.length === 0 ? (
          <p className="muted">This project uses no Lua effects.</p>
        ) : (
          <ul className="plain-list">
            {report.dependencies.map((d) => (
              <li key={d.id}>
                <span className="mono">{d.id}</span> version {d.version}
                {d.bundled ? " (in this project)" : " (installed on this computer)"}
              </li>
            ))}
          </ul>
        )}
        {warnings.length > 0 && (
          <div className="stack">
            {warnings.map((w, i) => (
              <Notice key={i} kind="warning">
                <strong>{w.place}</strong>: {w.message}
              </Notice>
            ))}
          </div>
        )}
        {versionIds.map((id) => (
          <button key={id} disabled={busy} onClick={() => void accept(id)}>
            Accept the new version of {id}
          </button>
        ))}
      </Section>

      <SharedAbilitiesSection />
      <AbilityCheckerSection projectId={projectId} />

      <Section title={`Available effects (${lib.effects.length})`}>
        <label>
          Search
          <input value={filter} onChange={(e) => setFilter(e.target.value)} placeholder="Name, id or description" />
        </label>
        {lib.loading ? (
          <p className="muted">Loading…</p>
        ) : (
          <ul className="plain-list effect-list" aria-label="Available effects">
            {shown.map((e) => {
              const folder = e.source === "custom" ? folderOf(e.id) : undefined;
              return <EffectRow key={e.id} e={e} busy={busy} onOpen={installed(e.id) ? () => void open(installed(e.id)!.folder) : undefined} onCopy={folder ? () => void copy(folder, e.name) : undefined} />;
            })}
          </ul>
        )}
        <p className="muted small">
          Write your own with New Lua effect. To add one somebody else made, put its folder in the CustomEffects folder and press Reload. The scripting
          guide is docs/scripting.md; folders and manifests are described in docs/extensions.md.
        </p>
      </Section>

      {broken.length > 0 && (
        <Section title={`Effects that cannot be used (${broken.length})`}>
          <ul className="plain-list">
            {broken.map((d) => (
              <li key={d.folder}>
                <strong>{d.name ?? d.folder.split(/[\\/]/).pop()}</strong> <span className="muted mono small">{d.id ?? d.folder}</span>{" "}
                <span className={`badge ${d.status === "invalid" ? "bad" : "warning"}`}>{d.status}</span>{" "}
                <button type="button" className="link" disabled={busy} onClick={() => void open(d.folder)}>
                  Open in the editor
                </button>
                {d.errors.map((m, i) => (
                  <div key={i} className="small error">
                    {m}
                  </div>
                ))}
              </li>
            ))}
          </ul>
        </Section>
      )}
      {starting && (
        <NewEffectDialog
          onClose={() => setStarting(false)}
          onStart={(s) => {
            setStarting(false);
            setWork(startWork(s.manifest, s.code, taken));
          }}
        />
      )}
    </>
  );
}
