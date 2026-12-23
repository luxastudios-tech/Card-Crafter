// Copy computer opponents from another project on this computer. Homebrew
// finds the other game's resources, zones and cards by name and says what it
// had to leave out.
import { useEffect, useState } from "react";
import { api, call, errorMessage } from "../api/client";
import { dialogs } from "../api/dialogs";
import { Modal, Notice } from "../components/ui";

export interface OtherOpponent {
  id: string;
  name: string;
  description: string;
}
export interface CopiedOpponent {
  id: string;
  name: string;
  leftOut: string[];
}
export const copyApi = {
  list: (path: string) => call<OtherOpponent[]>("other_project_opponents", { path }),
  copy: (path: string, ids: string[]) => call<CopiedOpponent[]>("copy_opponents", { path, ids }),
};

/** `current`: the open project, which is not offered. */
export function CopyFromProject({ current, onClose, onCopied }: { current: { id: string; path: string }; onClose: () => void; onCopied: (c: CopiedOpponent[]) => void }) {
  const [projects, setProjects] = useState<{ path: string; name: string }[] | null>(null);
  const [path, setPath] = useState("");
  const [found, setFound] = useState<OtherOpponent[] | null>(null);
  const [picked, setPicked] = useState<Set<string>>(new Set());
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    void (async () => {
      // The projects folder, and projects opened from elsewhere.
      const [inFolder, config] = await Promise.all([api.listProjects().catch(() => []), api.getConfig().catch(() => null)]);
      const all = [...inFolder.flatMap((p) => (p.summary ? [{ id: p.summary.id, path: p.path, name: p.summary.name }] : [])), ...(config?.recentProjects ?? [])];
      const seen = new Set([current.id]);
      setProjects(all.filter((p) => !seen.has(p.id) && seen.add(p.id)).map(({ path, name }) => ({ path, name })));
    })();
  }, [current.id]);

  const choose = async (p: string) => {
    setPath(p);
    setFound(null);
    setError(null);
    setPicked(new Set());
    if (!p) return;
    try {
      const list = await copyApi.list(p);
      setFound(list);
      setPicked(new Set(list.map((o) => o.id)));
    } catch (e) {
      setError(errorMessage(e));
    }
  };
  const browse = async () => {
    const p = await dialogs.pickFolder("Pick a project folder");
    if (!p) return;
    if (!projects?.some((x) => x.path === p)) setProjects([...(projects ?? []), { path: p, name: p.split(/[\\/]/).pop() || p }]);
    await choose(p);
  };
  const toggle = (id: string) => {
    const next = new Set(picked);
    if (!next.delete(id)) next.add(id);
    setPicked(next);
  };
  const copy = async () => {
    setBusy(true);
    setError(null);
    try {
      onCopied(await copyApi.copy(path, [...picked]));
    } catch (e) {
      setError(errorMessage(e));
      setBusy(false);
    }
  };

  return (
    <Modal title="Copy opponents from another project" onClose={onClose}>
      <p className="muted small">What an opponent refers to, such as a resource, a zone or a card, is looked up by name in this game. Anything this game does not have is left out, and you are told what.</p>
      <div className="row wrap">
        <label className="grow">
          Project
          <select aria-label="Project" value={path} disabled={!projects} onChange={(e) => void choose(e.target.value)}>
            <option value="">{projects && projects.length === 0 ? "No other projects found" : "Pick a project"}</option>
            {projects?.map((p) => (
              <option key={p.path} value={p.path}>
                {p.name}
              </option>
            ))}
          </select>
        </label>
        <button type="button" onClick={() => void browse()}>
          Another folder…
        </button>
      </div>
      {found && found.length === 0 && <p>That project has no computer opponents of its own.</p>}
      {found && found.length > 0 && (
        <ul className="plain-list stack tight" aria-label="Opponents to copy">
          {found.map((o) => (
            <li key={o.id}>
              <label className="check">
                <input type="checkbox" checked={picked.has(o.id)} onChange={() => toggle(o.id)} />
                <span>
                  {o.name}
                  {o.description && <small className="muted"> · {o.description}</small>}
                </span>
              </label>
            </li>
          ))}
        </ul>
      )}
      {error && <Notice kind="error">{error}</Notice>}
      <div className="modal-actions">
        <button type="button" onClick={onClose}>
          Cancel
        </button>
        <button type="button" className="primary" disabled={busy || picked.size === 0} onClick={() => void copy()}>
          {picked.size > 1 ? `Copy ${picked.size} opponents` : "Copy"}
        </button>
      </div>
    </Modal>
  );
}
