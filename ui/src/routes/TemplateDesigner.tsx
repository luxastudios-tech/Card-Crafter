// The visual template designer: component toolbar and layers on the left,
// the card canvas in the middle, properties on the right.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Link, Navigate, useNavigate, useParams } from "react-router-dom";
import { api, errorMessage } from "../api/client";
import type { Asset, Card, Component, SetupItem, SetupSnapshot, TemplateData, VersionSummary } from "../api/types";
import { ConfirmDialog, Modal, Notice, PageHeader, formatDate } from "../components/ui";
import { screenCtx } from "../render/CardFace";
import type { CardLike } from "../render/resolve";
import { DesignerCanvas } from "../templates/DesignerCanvas";
import { ADD_BUTTONS, fieldOptions, freshId, newComponent, sampleCard, type AddKind } from "../templates/model";
import { ComponentProperties, TemplateProperties } from "../templates/Properties";
import { UpdateDialog } from "../templates/UpdateDialog";
import { useApp } from "../state/AppContext";

const HISTORY = 100;

export function TemplateDesigner() {
  const { project } = useApp();
  const { id } = useParams();
  const navigate = useNavigate();
  const [snap, setSnap] = useState<SetupSnapshot | null>(null);
  const [assets, setAssets] = useState<Asset[]>([]);
  const [item, setItem] = useState<SetupItem<TemplateData> | null>(null);
  const [name, setName] = useState("");
  const [doc, setDoc] = useState<TemplateData | null>(null);
  const [past, setPast] = useState<TemplateData[]>([]);
  const [future, setFuture] = useState<TemplateData[]>([]);
  const [dirty, setDirty] = useState(false);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [previewId, setPreviewId] = useState<string>("sample");
  const [cards, setCards] = useState<Card[]>([]);
  const [zoom, setZoom] = useState(1);
  const [gridSnap, setGridSnap] = useState(5);
  const [guides, setGuides] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [status, setStatus] = useState<string | null>(null);
  const [publishing, setPublishing] = useState(false);
  const [note, setNote] = useState("");
  const [updateVersion, setUpdateVersion] = useState<number | null>(null);
  const [versions, setVersions] = useState<VersionSummary[] | null>(null);
  const [confirmLeave, setConfirmLeave] = useState(false);
  const [confirmRestore, setConfirmRestore] = useState<number | null>(null);
  const readOnly = !!project?.readOnly;

  const load = useCallback(async () => {
    const [s, a] = await Promise.all([api.getSetup(), api.listAssets()]);
    setSnap(s);
    setAssets(a);
    const t = s.templates.find((x) => x.id === id) ?? null;
    setItem(t);
    return { s, t };
  }, [id]);

  useEffect(() => {
    if (!project) return;
    let off = false;
    (async () => {
      try {
        const { s, t } = await load();
        if (off || !t) return;
        setName(t.name);
        setDoc(t.data);
        setPast([]);
        setFuture([]);
        setDirty(false);
        const users = s.cardTypes.filter((ty) => ty.data.templateId === t.id).map((ty) => ty.id);
        const page = await api.queryCards({ limit: 200, sort: { by: "name", descending: false } });
        if (off) return;
        const using = page.cards.filter((c) => (c.templateId ?? (users.includes(c.cardTypeId) ? t.id : null)) === t.id);
        setCards(using.length ? using : page.cards);
      } catch (e) {
        setError(errorMessage(e));
      }
    })();
    return () => {
      off = true;
    };
  }, [project, load]);

  // Warn before closing the window with unsaved changes.
  useEffect(() => {
    if (!dirty) return;
    const h = (e: BeforeUnloadEvent) => e.preventDefault();
    window.addEventListener("beforeunload", h);
    return () => window.removeEventListener("beforeunload", h);
  }, [dirty]);

  const fields = useMemo(() => (snap ? fieldOptions(snap, id ?? null) : []), [snap, id]);
  const previewType = useMemo(() => {
    if (!snap) return undefined;
    return snap.cardTypes.find((t) => t.data.templateId === id) ?? snap.cardTypes[0];
  }, [snap, id]);
  const previewCard: CardLike | null = useMemo(() => {
    if (!snap) return null;
    const real = cards.find((c) => c.id === previewId);
    return real ?? sampleCard(snap, previewType);
  }, [snap, cards, previewId, previewType]);

  /** Apply a change as one undo step. */
  const commit = useCallback(
    (next: TemplateData, from?: TemplateData) => {
      setPast((p) => [...p.slice(-HISTORY + 1), from ?? doc!]);
      setFuture([]);
      setDoc(next);
      setDirty(true);
      setStatus(null);
    },
    [doc],
  );
  const updateComponent = (c: Component, prevId = c.id) => {
    if (!doc) return;
    commit({ ...doc, components: doc.components.map((x) => (x.id === prevId ? c : x)) });
    if (prevId !== c.id) setSelectedId(c.id);
  };
  const undo = useCallback(() => {
    if (!past.length || !doc) return;
    setFuture((f) => [doc, ...f]);
    setDoc(past[past.length - 1]);
    setPast((p) => p.slice(0, -1));
    setDirty(true);
  }, [past, doc]);
  const redo = useCallback(() => {
    if (!future.length || !doc) return;
    setPast((p) => [...p, doc]);
    setDoc(future[0]);
    setFuture((f) => f.slice(1));
    setDirty(true);
  }, [future, doc]);

  const add = (kind: AddKind) => {
    if (!doc) return;
    const c = newComponent(kind, doc, fields);
    commit({ ...doc, components: [...doc.components, c] });
    setSelectedId(c.id);
  };
  const remove = useCallback(
    (cid: string) => {
      if (!doc) return;
      commit({ ...doc, components: doc.components.filter((c) => c.id !== cid) });
      setSelectedId(null);
    },
    [doc, commit],
  );
  const duplicate = useCallback(
    (cid: string) => {
      if (!doc) return;
      const c = doc.components.find((x) => x.id === cid);
      if (!c) return;
      const copy = { ...c, id: freshId(doc, c.id), name: `${c.name || c.id} copy`, x: c.x + 20, y: c.y + 20, locked: false };
      const i = doc.components.indexOf(c);
      const list = [...doc.components];
      list.splice(i + 1, 0, copy);
      commit({ ...doc, components: list });
      setSelectedId(copy.id);
    },
    [doc, commit],
  );
  const moveLayer = (cid: string, dir: 1 | -1) => {
    if (!doc) return;
    const i = doc.components.findIndex((c) => c.id === cid);
    const j = i + dir;
    if (i < 0 || j < 0 || j >= doc.components.length) return;
    const list = [...doc.components];
    [list[i], list[j]] = [list[j], list[i]];
    commit({ ...doc, components: list });
  };

  const save = useCallback(async () => {
    if (!doc || !item) return false;
    setError(null);
    try {
      const out = (await api.saveSetupItem("template", { id: item.id, name, data: doc })) as SetupItem<TemplateData>;
      setItem(out);
      setDoc(out.data);
      setDirty(false);
      setStatus("Saved. Publish a new version to use these changes on cards.");
      const s = await api.getSetup();
      setSnap(s);
      return true;
    } catch (e) {
      setError(errorMessage(e));
      return false;
    }
  }, [doc, item, name]);

  async function publish() {
    if (!item) return;
    if (dirty && !(await save())) return;
    try {
      const v = await api.publishTemplate(item.id, note);
      setPublishing(false);
      setNote("");
      const { s } = await load();
      const info = s.templateInfo.find((i) => i.id === item.id);
      setStatus(`Published version ${v}.`);
      if (info && info.outdatedCount > 0) setUpdateVersion(v);
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  async function openVersions() {
    if (!item) return;
    try {
      setVersions(await api.templateVersions(item.id));
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  async function restore(v: number) {
    if (!item) return;
    setConfirmRestore(null);
    try {
      const out = (await api.restoreTemplateVersion(item.id, v)) as SetupItem<TemplateData>;
      commit(out.data);
      setDirty(false);
      setItem(out);
      setVersions(null);
      setStatus(`Version ${v} restored into the working copy.`);
      const s = await api.getSetup();
      setSnap(s);
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  // Keyboard shortcuts.
  const keyState = useRef({ undo, redo, remove, duplicate, save, selectedId, doc, commit, readOnly });
  keyState.current = { undo, redo, remove, duplicate, save, selectedId, doc, commit, readOnly };
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const k = keyState.current;
      const tag = (e.target as HTMLElement | null)?.tagName;
      const typing = tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT";
      const mod = e.ctrlKey || e.metaKey;
      if (mod && e.key.toLowerCase() === "s") {
        e.preventDefault();
        if (!k.readOnly) void k.save();
        return;
      }
      if (typing || k.readOnly || document.querySelector(".modal")) return;
      if (mod && e.key.toLowerCase() === "z") {
        e.preventDefault();
        if (e.shiftKey) k.redo();
        else k.undo();
      } else if (mod && e.key.toLowerCase() === "y") {
        e.preventDefault();
        k.redo();
      } else if (mod && e.key.toLowerCase() === "d" && k.selectedId) {
        e.preventDefault();
        k.duplicate(k.selectedId);
      } else if ((e.key === "Delete" || e.key === "Backspace") && k.selectedId) {
        e.preventDefault();
        k.remove(k.selectedId);
      } else if (e.key.startsWith("Arrow") && k.selectedId && k.doc) {
        const c = k.doc.components.find((x) => x.id === k.selectedId);
        if (!c || c.locked) return;
        e.preventDefault();
        const step = e.shiftKey ? 10 : 1;
        const dx = e.key === "ArrowLeft" ? -step : e.key === "ArrowRight" ? step : 0;
        const dy = e.key === "ArrowUp" ? -step : e.key === "ArrowDown" ? step : 0;
        k.commit({ ...k.doc, components: k.doc.components.map((x) => (x.id === c.id ? { ...x, x: x.x + dx, y: x.y + dy } : x)) });
      } else if (e.key === "Escape") {
        setSelectedId(null);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  if (!project) return <Navigate to="/projects" replace />;
  if (!snap) return error ? <Notice kind="error">{error}</Notice> : <p className="muted">Loading…</p>;
  if (!item || !doc || !previewCard)
    return (
      <>
        <PageHeader title="Template not found" subtitle={<Link to="/templates">← Back to templates</Link>} />
      </>
    );

  const info = snap.templateInfo.find((i) => i.id === item.id);
  const selected = doc.components.find((c) => c.id === selectedId) ?? null;
  const usedBy = snap.cardTypes.filter((t) => t.data.templateId === item.id);
  const leave = () => (dirty ? setConfirmLeave(true) : navigate("/templates"));

  return (
    <div className="designer">
      <PageHeader
        title={name || "Template"}
        subtitle={
          <>
            <button className="link" onClick={leave}>
              ← Back to templates
            </button>
            {"  ·  "}
            {info ? `Version ${info.latestVersion}` : "Not published"}
            {(dirty || info?.hasDraftChanges) && <span className="badge warning">{dirty ? "Unsaved changes" : "Unpublished changes"}</span>}
            {usedBy.length > 0 && <span className="muted"> · Default for {usedBy.map((t) => t.name).join(", ")}</span>}
          </>
        }
        actions={
          <>
            <button onClick={undo} disabled={!past.length || readOnly} title="Undo (Ctrl+Z)">
              Undo
            </button>
            <button onClick={redo} disabled={!future.length || readOnly} title="Redo (Ctrl+Shift+Z)">
              Redo
            </button>
            <button onClick={() => void openVersions()}>Versions</button>
            <button onClick={() => void save()} disabled={!dirty || readOnly} title="Save the working copy (Ctrl+S)">
              Save draft
            </button>
            <button className="primary" onClick={() => setPublishing(true)} disabled={readOnly || (!dirty && !info?.hasDraftChanges)}>
              Publish…
            </button>
          </>
        }
      />
      {error && (
        <Notice kind="error" onDismiss={() => setError(null)}>
          {error}
        </Notice>
      )}
      {status && !error && <Notice kind="success">{status}</Notice>}
      {info && info.outdatedCount > 0 && (
        <Notice kind="info">
          {info.outdatedCount} card{info.outdatedCount === 1 ? " uses" : "s use"} an earlier version of this template.{" "}
          <button className="link" onClick={() => setUpdateVersion(info.latestVersion)}>
            Review update
          </button>
        </Notice>
      )}
      <div className="designer-grid">
        <aside className="panel designer-left" aria-label="Components and layers">
          <h3>Add</h3>
          <div className="add-buttons">
            {ADD_BUTTONS.map((b) => (
              <button key={b.kind} type="button" title={b.help} disabled={readOnly} onClick={() => add(b.kind)}>
                {b.label}
              </button>
            ))}
          </div>
          <h3>Layers</h3>
          <p className="muted small">Top of the list is drawn on top.</p>
          <ol className="layers" aria-label="Layers">
            {[...doc.components].reverse().map((c) => {
              const i = doc.components.indexOf(c);
              return (
                <li key={c.id} className={c.id === selectedId ? "selected" : ""}>
                  <button type="button" className="layer-name" onClick={() => setSelectedId(c.id)} aria-pressed={c.id === selectedId}>
                    {c.name || c.id}
                    {c.hidden && <small className="muted"> (hidden)</small>}
                    {c.locked && <small className="muted"> (locked)</small>}
                  </button>
                  <button type="button" className="icon" aria-label={`Bring ${c.name || c.id} forward`} disabled={readOnly || i === doc.components.length - 1} onClick={() => moveLayer(c.id, 1)}>
                    ↑
                  </button>
                  <button type="button" className="icon" aria-label={`Send ${c.name || c.id} backward`} disabled={readOnly || i === 0} onClick={() => moveLayer(c.id, -1)}>
                    ↓
                  </button>
                  <button type="button" className="icon" aria-label={`${c.hidden ? "Show" : "Hide"} ${c.name || c.id}`} disabled={readOnly} onClick={() => updateComponent({ ...c, hidden: !c.hidden })}>
                    {c.hidden ? "Show" : "Hide"}
                  </button>
                </li>
              );
            })}
            {doc.components.length === 0 && <li className="muted small">No components yet.</li>}
          </ol>
        </aside>
        <section className="designer-center" aria-label="Canvas">
          <div className="row wrap designer-toolbar">
            <label className="inline">
              Preview
              <select aria-label="Preview card" value={previewId} onChange={(e) => setPreviewId(e.target.value)}>
                <option value="sample">Sample card{previewType ? ` (${previewType.name})` : ""}</option>
                {cards.map((c) => (
                  <option key={c.id} value={c.id}>
                    {c.name}
                  </option>
                ))}
              </select>
            </label>
            <label className="inline">
              Zoom
              <select aria-label="Zoom" value={zoom} onChange={(e) => setZoom(Number(e.target.value))}>
                <option value={0.5}>50%</option>
                <option value={0.75}>75%</option>
                <option value={1}>Fit</option>
                <option value={1.5}>150%</option>
                <option value={2}>200%</option>
              </select>
            </label>
            <label className="inline">
              Snap
              <select aria-label="Snap to grid" value={gridSnap} onChange={(e) => setGridSnap(Number(e.target.value))}>
                <option value={1}>Off</option>
                <option value={5}>5 px</option>
                <option value={10}>10 px</option>
                <option value={25}>25 px</option>
              </select>
            </label>
            <label className="check">
              <input type="checkbox" checked={guides} onChange={(e) => setGuides(e.target.checked)} />
              Outlines
            </label>
          </div>
          <div className="canvas-scroll">
            <DesignerCanvas
              doc={doc}
              card={previewCard}
              ctx={screenCtx(snap)}
              selectedId={selectedId}
              onSelect={setSelectedId}
              onPreview={(c) => setDoc((d) => (d ? { ...d, components: d.components.map((x) => (x.id === c.id ? c : x)) } : d))}
              onCommit={(before) => commit(doc, before)}
              zoom={zoom}
              snap={gridSnap}
              showGuides={guides}
            />
          </div>
          <p className="muted small">
            Drag to move, drag the handles to resize (Shift keeps proportions), arrow keys nudge. Alt+click selects what is underneath. Ctrl+D duplicates, Delete removes.
          </p>
        </section>
        <aside className="panel designer-right" aria-label="Properties">
          <label>
            Template name
            <input aria-label="Template name" value={name} maxLength={60} disabled={readOnly} onChange={(e) => (setName(e.target.value), setDirty(true))} />
          </label>
          {selected ? (
            <ComponentProperties
              key={selected.id}
              c={selected}
              doc={doc}
              fields={fields}
              assets={assets}
              disabled={readOnly}
              onChange={(c) => updateComponent(c, selected.id)}
              onRemove={() => remove(selected.id)}
              onDuplicate={() => duplicate(selected.id)}
            />
          ) : (
            <TemplateProperties doc={doc} disabled={readOnly} onChange={(d) => commit(d)} />
          )}
        </aside>
      </div>

      {publishing && (
        <Modal title="Publish a new version" onClose={() => setPublishing(false)}>
          <p>
            Publishing makes version {(info?.latestVersion ?? 0) + 1}. New cards use it right away. Existing cards keep their current version until you update them, after
            seeing a preview.
          </p>
          <label>
            What changed (optional)
            <input aria-label="Version note" value={note} maxLength={200} onChange={(e) => setNote(e.target.value)} placeholder="e.g. Bigger rules text" />
          </label>
          <div className="modal-actions">
            <button onClick={() => setPublishing(false)}>Cancel</button>
            <button className="primary" onClick={() => void publish()}>
              Publish
            </button>
          </div>
        </Modal>
      )}
      {updateVersion !== null && (
        <UpdateDialog
          templateId={item.id}
          version={updateVersion}
          snap={snap}
          onClose={() => setUpdateVersion(null)}
          onApplied={(n) => {
            setUpdateVersion(null);
            setStatus(`${n} card${n === 1 ? "" : "s"} updated to version ${updateVersion}.`);
            void load();
          }}
        />
      )}
      {versions && (
        <Modal title="Versions" onClose={() => setVersions(null)}>
          <table className="table compact">
            <thead>
              <tr>
                <th>Version</th>
                <th>Published</th>
                <th>Note</th>
                <th>Cards</th>
                <th />
              </tr>
            </thead>
            <tbody>
              {versions.map((v) => (
                <tr key={v.version}>
                  <td>{v.version}</td>
                  <td className="small">{formatDate(v.createdAt)}</td>
                  <td>{v.note || <span className="muted">—</span>}</td>
                  <td>{v.cardCount}</td>
                  <td className="nowrap">
                    <button className="link" disabled={readOnly} onClick={() => (dirty ? setConfirmRestore(v.version) : void restore(v.version))}>
                      Edit from this version
                    </button>{" "}
                    <button
                      className="link"
                      disabled={readOnly}
                      onClick={() => {
                        setVersions(null);
                        setUpdateVersion(v.version);
                      }}
                    >
                      Use on cards…
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
          <div className="modal-actions">
            <button onClick={() => setVersions(null)}>Close</button>
          </div>
        </Modal>
      )}
      {confirmRestore !== null && (
        <ConfirmDialog
          title={`Replace your unsaved changes with version ${confirmRestore}?`}
          message={<p>Your unsaved changes in the designer are replaced. Published versions are not affected.</p>}
          confirmLabel="Replace"
          danger
          onConfirm={() => void restore(confirmRestore)}
          onCancel={() => setConfirmRestore(null)}
        />
      )}
      {confirmLeave && (
        <ConfirmDialog
          title="Leave without saving?"
          message={<p>Your changes to this template have not been saved.</p>}
          confirmLabel="Discard changes"
          danger
          onConfirm={() => navigate("/templates")}
          onCancel={() => setConfirmLeave(false)}
        />
      )}
    </div>
  );
}
