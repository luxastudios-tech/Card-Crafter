// Template list: create, open, duplicate and delete card templates.
import { useCallback, useEffect, useState } from "react";
import { Navigate, useNavigate } from "react-router-dom";
import { api, errorMessage } from "../api/client";
import type { SetupItem, SetupSnapshot, TemplateData } from "../api/types";
import { ConfirmDialog, Modal, Notice, PageHeader } from "../components/ui";
import { screenCtx } from "../render/CardFace";
import { CardSvg } from "../render/CardSvg";
import { FRAME_STYLES, SIZE_PRESETS, emptyTemplate, normalizeTemplate, sampleCard, starterLayout, type FrameStyle } from "../templates/model";
import { FrameLibraryDialog, FramePreview, SaveFrameDialog, useFrameLibrary } from "../templates/FrameLibrary";
import { fitFrame } from "../templates/frames";
import { byFamily } from "../templates/families";
import { NewVariationDialog, latestData } from "../templates/FamilyDialogs";
import { looksApi, type FamilyLink } from "../api/looks";
import { useApp } from "../state/AppContext";

function NewTemplateDialog({ snap, onClose, onCreated }: { snap: SetupSnapshot; onClose: () => void; onCreated: (id: string) => void }) {
  const [name, setName] = useState("");
  const [size, setSize] = useState("standard");
  const [start, setStart] = useState<string>(snap.cardTypes[0] ? `type:${snap.cardTypes[0].id}` : "blank");
  const [setDefault, setSetDefault] = useState(false);
  const [style, setStyle] = useState<FrameStyle>("classic");
  /** File name of one of the creator's own frames, instead of a built-in style. */
  const [mine, setMine] = useState<string | null>(null);
  const { library } = useFrameLibrary();
  const frame = library?.frames.find((f) => f.file === mine);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const preset = SIZE_PRESETS.find((p) => p.id === size)!;
  const ty = start.startsWith("type:") ? snap.cardTypes.find((t) => `type:${t.id}` === start) : undefined;

  async function create() {
    setError(null);
    setBusy(true);
    try {
      let data = emptyTemplate(preset.width, preset.height);
      if (frame) {
        const own = normalizeTemplate(await looksApi.useFrame(frame.file));
        data = ty ? fitFrame(own, frame.fields, ty).data : own;
      } else if (ty) data.components = starterLayout(ty, preset.width, preset.height, style);
      const out = await api.saveSetupItem("template", { id: null, name: name.trim(), data });
      if (ty && setDefault) await api.saveSetupItem("cardType", { id: ty.id, name: ty.name, data: { ...ty.data, templateId: out.id } });
      onCreated(out.id);
    } catch (e) {
      setError(errorMessage(e));
      setBusy(false);
    }
  }

  return (
    <Modal title="New template" onClose={onClose}>
      <label>
        Name
        <input aria-label="Name" value={name} maxLength={60} onChange={(e) => setName(e.target.value)} placeholder="e.g. Creature frame" />
      </label>
      <label>
        Card size
        <select aria-label="Card size" value={size} disabled={!!frame} onChange={(e) => setSize(e.target.value)}>
          {SIZE_PRESETS.map((p) => (
            <option key={p.id} value={p.id}>
              {p.label}
            </option>
          ))}
        </select>
        {frame && (
          <small className="muted">
            Your frame keeps its own size: {frame.data.width} × {frame.data.height}.
          </small>
        )}
      </label>
      <label>
        Start from
        <select aria-label="Start from" value={start} onChange={(e) => setStart(e.target.value)}>
          <option value="blank">A blank card</option>
          {snap.cardTypes.map((t) => (
            <option key={t.id} value={`type:${t.id}`}>
              A layout for {t.name} (its fields placed for you)
            </option>
          ))}
        </select>
      </label>
      {ty && (
        <fieldset>
          <legend>Frame style</legend>
          <div className="frame-styles" role="radiogroup" aria-label="Frame style">
            {FRAME_STYLES.map((fs) => (
              <button
                key={fs.id}
                type="button"
                role="radio"
                aria-checked={!frame && style === fs.id}
                aria-label={fs.label}
                title={fs.help}
                className={`frame-style${!frame && style === fs.id ? " selected" : ""}`}
                onClick={() => (setStyle(fs.id), setMine(null))}
              >
                <CardSvg
                  template={{ ...emptyTemplate(preset.width, preset.height), components: starterLayout(ty, preset.width, preset.height, fs.id) }}
                  card={sampleCard(snap, ty)}
                  ctx={screenCtx(snap)}
                  width="100%"
                  title={`${fs.label} preview`}
                />
                <span>{fs.label}</span>
              </button>
            ))}
          </div>
        </fieldset>
      )}
      {!!library?.frames.length && (
        <fieldset>
          <legend>My frames</legend>
          <div className="frame-styles" role="radiogroup" aria-label="My frames">
            {library.frames.map((f) => (
              <button
                key={f.file}
                type="button"
                role="radio"
                aria-checked={mine === f.file}
                aria-label={f.name}
                className={`frame-style${mine === f.file ? " selected" : ""}`}
                onClick={() => setMine(mine === f.file ? null : f.file)}
              >
                <FramePreview frame={f} ty={ty} snap={snap} />
                <span>{f.name}</span>
              </button>
            ))}
          </div>
          {frame && ty && <FrameFit unmatched={fitFrame(normalizeTemplate(frame.data), frame.fields, ty).unmatched} typeName={ty.name} />}
        </fieldset>
      )}
      {ty && (
        <label className="check">
          <input type="checkbox" checked={setDefault} onChange={(e) => setSetDefault(e.target.checked)} />
          Make it the default template for {ty.name}
        </label>
      )}
      {error && <Notice kind="error">{error}</Notice>}
      <div className="modal-actions">
        <button onClick={onClose}>Cancel</button>
        <button className="primary" disabled={!name.trim() || busy} onClick={() => void create()}>
          Create and open
        </button>
      </div>
    </Modal>
  );
}

/** What happens to a frame's layers that show something this card type does not have. */
function FrameFit({ unmatched, typeName }: { unmatched: string[]; typeName: string }) {
  if (!unmatched.length) return null;
  return (
    <p className="muted small">
      {typeName} has no field for {unmatched.join(", ")}. {unmatched.length === 1 ? "That layer starts" : "Those layers start"} hidden; pick a field for {unmatched.length === 1 ? "it" : "them"} in the designer.
    </p>
  );
}

export function Templates() {
  const { project } = useApp();
  const navigate = useNavigate();
  const [snap, setSnap] = useState<SetupSnapshot | null>(null);
  const [links, setLinks] = useState<FamilyLink[]>([]);
  const [varying, setVarying] = useState<SetupItem<TemplateData> | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [creating, setCreating] = useState(false);
  const [deleting, setDeleting] = useState<SetupItem<TemplateData> | null>(null);
  const [framing, setFraming] = useState<SetupItem<TemplateData> | null>(null);
  const [managing, setManaging] = useState(false);
  const [message, setMessage] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      const [s, l] = await Promise.all([api.getSetup(), looksApi.templateFamilies()]);
      setSnap(s);
      setLinks(l);
    } catch (e) {
      setError(errorMessage(e));
    }
  }, []);
  useEffect(() => {
    if (project) void load();
  }, [project, load]);

  if (!project) return <Navigate to="/projects" replace />;
  if (!snap) return error ? <Notice kind="error">{error}</Notice> : <p className="muted">Loading…</p>;
  const readOnly = project.readOnly;

  async function duplicate(t: SetupItem<TemplateData>) {
    try {
      let name = `${t.name} (copy)`.slice(0, 60);
      for (let n = 2; snap!.templates.some((x) => x.name.toLowerCase() === name.toLowerCase()); n++) name = `${t.name} (copy ${n})`.slice(0, 60);
      const base = links.find((l) => l.templateId === t.id)?.baseId;
      const out = base ? await looksApi.createVariation(base, name, t.data, t.id) : await api.saveSetupItem("template", { id: null, name, data: t.data });
      navigate(`/templates/${out.id}`);
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  async function remove(t: SetupItem<TemplateData>) {
    setDeleting(null);
    try {
      await api.deleteSetupItem("template", t.id, true);
      setMessage(`Deleted "${t.name}".`);
      await load();
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  return (
    <>
      <PageHeader
        title="Templates"
        subtitle="Card layouts. Each card type has a default template, and each card can pick another one."
        actions={
          <>
            <button onClick={() => setManaging(true)}>My frames</button>
            <button className="primary" disabled={readOnly} onClick={() => setCreating(true)}>
              New template
            </button>
          </>
        }
      />
      {error && (
        <Notice kind="error" onDismiss={() => setError(null)}>
          {error}
        </Notice>
      )}
      {message && <Notice kind="success">{message}</Notice>}
      {snap.templates.length === 0 ? (
        <div className="panel empty-state">
          <p>No templates yet. A template decides how cards look: where the name, artwork, cost, rules text and stats go, and their colors and fonts.</p>
          <button className="primary" disabled={readOnly} onClick={() => setCreating(true)}>
            Create your first template
          </button>
        </div>
      ) : (
        <ul className="template-grid" aria-label="Templates">
          {byFamily(snap.templates, links).map(({ item: t, base }) => {
            const info = snap.templateInfo.find((i) => i.id === t.id);
            const users = snap.cardTypes.filter((ty) => ty.data.templateId === t.id);
            const latest = latestData(t, snap);
            const link = links.find((l) => l.templateId === t.id);
            return (
              <li key={t.id} className={`panel template-tile${base ? " variation" : ""}`}>
                <button className="tile-body" onClick={() => navigate(`/templates/${t.id}`)} aria-label={`Open ${t.name}`}>
                  <CardSvg template={latest} card={sampleCard(snap, users[0] ?? snap.cardTypes[0])} ctx={screenCtx(snap)} width="100%" className="tile-face" title={t.name} />
                </button>
                <div className="stack tight">
                  <strong>{t.name}</strong>
                  <small className="muted">
                    {t.data.width} × {t.data.height} · version {info?.latestVersion ?? "—"}
                    {info?.hasDraftChanges && " · unpublished changes"}
                  </small>
                  <small className="muted">
                    {users.length ? `Default for ${users.map((u) => u.name).join(", ")}` : "Not a default template"} · {info?.cardCount ?? 0} card{info?.cardCount === 1 ? "" : "s"}
                  </small>
                  {base && <small className="muted">Variation of {base.name}</small>}
                  {link && link.baseVersion < link.latestBaseVersion && <small className="warning-text">Behind {base?.name ?? "its base"}</small>}
                  {info && info.outdatedCount > 0 && <small className="warning-text">{info.outdatedCount} on an older version</small>}
                  {t.isDemo && <small className="badge">Demo</small>}
                  <div className="row wrap">
                    <button onClick={() => navigate(`/templates/${t.id}`)}>Edit</button>
                    <button disabled={readOnly} onClick={() => void duplicate(t)}>
                      Duplicate
                    </button>
                    {!base && (
                      <button disabled={readOnly} onClick={() => setVarying(t)} title="A template that follows this one and keeps only what you change">
                        New variation
                      </button>
                    )}
                    <button onClick={() => setFraming(t)} title="Keep this layout to start new templates from, in any project">
                      Save as frame
                    </button>
                    <button className="danger-text" disabled={readOnly} onClick={() => setDeleting(t)}>
                      Delete
                    </button>
                  </div>
                </div>
              </li>
            );
          })}
        </ul>
      )}
      {creating && <NewTemplateDialog snap={snap} onClose={() => setCreating(false)} onCreated={(id) => navigate(`/templates/${id}`)} />}
      {varying && <NewVariationDialog base={varying} snap={snap} onClose={() => setVarying(null)} onCreated={(id) => navigate(`/templates/${id}`)} />}
      {managing && <FrameLibraryDialog snap={snap} onClose={() => setManaging(false)} />}
      {framing && (
        <SaveFrameDialog
          data={framing.data}
          name={framing.name}
          templateId={framing.id}
          snap={snap}
          onClose={() => setFraming(null)}
          onSaved={(n) => {
            setFraming(null);
            setMessage(`Saved "${n}" to My frames. New templates in any project can start from it.`);
          }}
        />
      )}
      {deleting && (
        <ConfirmDialog
          title={`Delete "${deleting.name}"?`}
          message={<p>Its versions are deleted too. A template that a card type or card still uses cannot be deleted; pick another template for them first.{links.some((l) => l.baseId === deleting.id) && " Its variations keep their look and stop following it."}</p>}
          confirmLabel="Delete"
          danger
          onConfirm={() => void remove(deleting)}
          onCancel={() => setDeleting(null)}
        />
      )}
    </>
  );
}
