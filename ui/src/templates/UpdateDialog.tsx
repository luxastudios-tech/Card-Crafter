// After publishing (or from the version list): show which cards would move
// to a template version, with before and after previews, and apply it to
// all of them or to the ones the user picks.
import { useEffect, useState } from "react";
import { api, errorMessage } from "../api/client";
import type { Card, SetupSnapshot, TemplateData, UpdatePreview } from "../api/types";
import { Modal, Notice } from "../components/ui";
import { screenCtx } from "../render/CardFace";
import { CardSvg } from "../render/CardSvg";

export function UpdateDialog({ templateId, version, snap, onClose, onApplied }: { templateId: string; version: number; snap: SetupSnapshot; onClose: () => void; onApplied: (n: number) => void }) {
  const [preview, setPreview] = useState<UpdatePreview | null>(null);
  const [target, setTarget] = useState<TemplateData | null>(null);
  const [cards, setCards] = useState<Card[]>([]);
  const [chosen, setChosen] = useState<Set<string>>(new Set());
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    let off = false;
    (async () => {
      try {
        const [p, v] = await Promise.all([api.templateUpdatePreview(templateId, version), api.getTemplateVersion(templateId, version)]);
        if (off) return;
        setPreview(p);
        setTarget(v.data);
        setChosen(new Set(p.cards.map((c) => c.cardId)));
        if (p.cards.length) {
          const page = await api.queryCards({ ids: p.cards.slice(0, 200).map((c) => c.cardId), limit: 200 });
          if (!off) setCards(page.cards);
        }
      } catch (e) {
        setError(errorMessage(e));
      }
    })();
    return () => {
      off = true;
    };
  }, [templateId, version]);

  async function apply(ids: string[] | null) {
    setBusy(true);
    setError(null);
    try {
      onApplied(await api.applyTemplateVersion(templateId, version, ids));
    } catch (e) {
      setError(errorMessage(e));
      setBusy(false);
    }
  }

  const ctx = screenCtx(snap);
  const versionData = (v: number) => snap.templateVersions.find((x) => x.templateId === templateId && x.version === v)?.data;
  const toggle = (id: string) => setChosen((s) => {
    const n = new Set(s);
    if (n.has(id)) n.delete(id);
    else n.add(id);
    return n;
  });
  return (
    <Modal title={`Update cards to version ${version}?`} onClose={onClose}>
      {!preview && !error && <p className="muted">Checking which cards use this template…</p>}
      {preview && preview.cards.length === 0 && (
        <p>
          No card needs updating{preview.upToDate ? `: ${preview.upToDate} card${preview.upToDate === 1 ? " is" : "s are"} already on version ${version}` : ""}.
        </p>
      )}
      {preview && preview.cards.length > 0 && (
        <>
          <p>
            {preview.cards.length} card{preview.cards.length === 1 ? " uses" : "s use"} an earlier version. They keep their current look until you update them. Adjustments
            made on single cards are kept.
          </p>
          <ul className="update-list" aria-label="Cards to update">
            {preview.cards.map((u) => {
              const card = cards.find((c) => c.id === u.cardId);
              const from = versionData(u.fromVersion);
              return (
                <li key={u.cardId}>
                  <label className="check">
                    <input type="checkbox" checked={chosen.has(u.cardId)} onChange={() => toggle(u.cardId)} aria-label={`Update ${u.name}`} />
                    <strong>{u.name}</strong> <span className="muted small">version {u.fromVersion} → {version}</span>
                  </label>
                  {card && target && (
                    <div className="before-after">
                      {from ? <CardSvg template={from} card={card} ctx={ctx} width={110} title={`${u.name}, version ${u.fromVersion}`} /> : <span className="muted small">(old version)</span>}
                      <span aria-hidden>→</span>
                      <CardSvg template={target} card={card} ctx={ctx} width={110} title={`${u.name}, version ${version}`} />
                    </div>
                  )}
                  {u.unusedAdjustments.length > 0 && (
                    <small className="warning-text">
                      Its adjustments to {u.unusedAdjustments.join(", ")} have no effect in version {version} (they are kept in case the component comes back).
                    </small>
                  )}
                </li>
              );
            })}
          </ul>
        </>
      )}
      {error && <Notice kind="error">{error}</Notice>}
      <div className="modal-actions">
        <button onClick={onClose}>{preview?.cards.length ? "Not now" : "Close"}</button>
        {preview && preview.cards.length > 0 && (
          <>
            <button disabled={busy || chosen.size === 0 || chosen.size === preview.cards.length} onClick={() => void apply([...chosen])}>
              Update selected ({chosen.size})
            </button>
            <button className="primary" disabled={busy} onClick={() => void apply(null)}>
              Update all {preview.cards.length}
            </button>
          </>
        )}
      </div>
    </Modal>
  );
}
