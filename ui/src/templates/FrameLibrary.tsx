// The creator's own frames: saving a template as one, picking one for a new
// template, and tidying the library.
import { useCallback, useEffect, useState } from "react";
import { api, assetUrl, errorMessage } from "../api/client";
import { looksApi, type Frame, type FrameLibrary } from "../api/looks";
import type { CardTypeData, SetupItem, SetupSnapshot, TemplateData } from "../api/types";
import { ConfirmDialog, Modal, Notice, formatDate } from "../components/ui";
import { CardSvg } from "../render/CardSvg";
import { fitFrame, frameFields } from "./frames";
import { normalizeTemplate, sampleCard } from "./model";

export function useFrameLibrary(): { library: FrameLibrary | null; error: string | null; reload: () => Promise<void> } {
  const [library, setLibrary] = useState<FrameLibrary | null>(null);
  const [error, setError] = useState<string | null>(null);
  const reload = useCallback(async () => {
    try {
      setLibrary(await looksApi.listFrames());
      setError(null);
    } catch (e) {
      setError(errorMessage(e));
    }
  }, []);
  useEffect(() => {
    void reload();
  }, [reload]);
  return { library, error, reload };
}

/** A frame drawn with a sample card, using the pictures inside the frame file. */
export function FramePreview({ frame, ty, snap }: { frame: Frame; ty: SetupItem<CardTypeData> | undefined; snap: SetupSnapshot }) {
  const raw = normalizeTemplate(frame.data);
  const fitted = ty ? fitFrame(raw, frame.fields, ty).data : raw;
  // Its fonts join the project only when the frame is used; until then the
  // preview shows their stand-ins.
  const plain = { ...fitted, components: fitted.components.map((c) => (c.font.assetId ? { ...c, font: { ...c.font, assetId: null } } : c)) };
  return (
    <CardSvg
      template={plain}
      card={sampleCard(snap, ty)}
      ctx={{ snap, assetHref: (id) => frame.images[id] ?? assetUrl(id) }}
      width="100%"
      title={`${frame.name} preview`}
    />
  );
}

export function SaveFrameDialog({ data, name: first, templateId, snap, onClose, onSaved }: { data: TemplateData; name: string; templateId: string; snap: SetupSnapshot; onClose: () => void; onSaved: (name: string) => void }) {
  const [name, setName] = useState(first);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  async function save() {
    setBusy(true);
    setError(null);
    try {
      await looksApi.saveFrame(name.trim(), data, frameFields(snap, templateId));
      onSaved(name.trim());
    } catch (e) {
      setError(errorMessage(e));
      setBusy(false);
    }
  }
  return (
    <Modal title="Save as frame" onClose={onClose}>
      <p>Keeps a copy of this layout in your frame library, with its pictures and fonts. New templates in any project can start from it. Later changes to this template do not change the frame.</p>
      <label>
        Frame name
        <input aria-label="Frame name" value={name} maxLength={60} onChange={(e) => setName(e.target.value)} />
      </label>
      {error && <Notice kind="error">{error}</Notice>}
      <div className="modal-actions">
        <button onClick={onClose}>Cancel</button>
        <button className="primary" disabled={!name.trim() || busy} onClick={() => void save()}>
          Save frame
        </button>
      </div>
    </Modal>
  );
}

/** The whole library: rename, remove, open the folder. */
export function FrameLibraryDialog({ snap, onClose }: { snap: SetupSnapshot; onClose: () => void }) {
  const { library, error: loadError, reload } = useFrameLibrary();
  const [error, setError] = useState<string | null>(null);
  const [renaming, setRenaming] = useState<{ file: string; name: string } | null>(null);
  const [removing, setRemoving] = useState<Frame | null>(null);
  const run = async (f: () => Promise<unknown>) => {
    setError(null);
    try {
      await f();
      setRenaming(null);
      await reload();
    } catch (e) {
      setError(errorMessage(e));
    }
  };
  if (removing)
    return (
      <ConfirmDialog
        title={`Remove "${removing.name}"?`}
        message={<p>Templates already made from this frame are not affected. The file is moved to the &quot;removed&quot; folder inside your frames folder, not deleted.</p>}
        confirmLabel="Remove"
        danger
        onConfirm={() => {
          setRemoving(null);
          void run(() => looksApi.removeFrame(removing.file));
        }}
        onCancel={() => setRemoving(null)}
      />
    );
  return (
    <Modal title="My frames" onClose={onClose}>
      <p className="muted small">Frames you saved from your templates. They are offered in New template, in every project.</p>
      {(error ?? loadError) && <Notice kind="error">{error ?? loadError}</Notice>}
      {library?.problems.map((p) => (
        <Notice key={p} kind="warning">
          {p}
        </Notice>
      ))}
      {library?.frames.length === 0 && <p>No frames yet. Use &quot;Save as frame&quot; on any template to add one.</p>}
      {!!library?.frames.length && (
        <ul className="frame-library" aria-label="My frames">
          {library.frames.map((f) => (
            <li key={f.file}>
              <div className="frame-library-face">
                <FramePreview frame={f} ty={undefined} snap={snap} />
              </div>
              {renaming?.file === f.file ? (
                <form
                  className="stack tight"
                  onSubmit={(e) => {
                    e.preventDefault();
                    if (renaming.name.trim()) void run(() => looksApi.renameFrame(f.file, renaming.name.trim()));
                  }}
                >
                  <input aria-label={`New name for ${f.name}`} autoFocus maxLength={60} value={renaming.name} onChange={(e) => setRenaming({ file: f.file, name: e.target.value })} />
                  <div className="row">
                    <button type="submit" disabled={!renaming.name.trim()}>
                      Save name
                    </button>
                    <button type="button" onClick={() => setRenaming(null)}>
                      Cancel
                    </button>
                  </div>
                </form>
              ) : (
                <div className="stack tight">
                  <strong>{f.name}</strong>
                  <small className="muted">
                    {f.data.width} × {f.data.height}
                    {f.savedAt && ` · ${formatDate(f.savedAt)}`}
                  </small>
                  <div className="row">
                    <button type="button" aria-label={`Rename ${f.name}`} onClick={() => setRenaming({ file: f.file, name: f.name })}>
                      Rename
                    </button>
                    <button type="button" className="danger-text" aria-label={`Remove ${f.name}`} onClick={() => setRemoving(f)}>
                      Remove
                    </button>
                  </div>
                </div>
              )}
            </li>
          ))}
        </ul>
      )}
      <div className="modal-actions">
        <button onClick={() => void run(() => api.reveal("frames"))}>Show folder</button>
        <button className="primary" onClick={onClose}>
          Close
        </button>
      </div>
    </Modal>
  );
}
