// Card editor side panel: live preview with the card's template, the
// template picker, version updates, per-card adjustments and image export.
import { useState, type ReactNode } from "react";
import { api, errorMessage } from "../api/client";
import type { Card, LayoutOverride, SetupSnapshot } from "../api/types";
import { Notice } from "../components/ui";
import { CardSvg } from "../render/CardSvg";
import { screenCtx } from "../render/CardFace";
import { LivingCard } from "../render/LivingCard";
import { exportCardPng } from "../render/exportPng";
import { cardType, templateForCard, type CardLike } from "../render/resolve";

interface Props {
  snap: SetupSnapshot;
  /** The card as being edited (unsaved values). */
  draft: CardLike;
  /** The saved card, if any. */
  card: Card | null;
  templateChoice: string | null;
  onTemplateChoice: (id: string | null) => void;
  layout: Record<string, LayoutOverride>;
  onLayout: (l: Record<string, LayoutOverride>) => void;
  readOnly: boolean;
  /** Called after the card moved to another template version. */
  onUpdated: () => void;
  /**
   * simple: only the card and its template's name (Overview, Configuration
   * and Effects tabs). designer: the template picker and every per-card
   * adjustment, open (Designer tab). Default: everything, adjustments folded.
   */
  mode?: "simple" | "designer" | "full";
  /** Simple mode: open the Designer tab. */
  onOpenDesigner?: () => void;
  /** The template used when none is picked; missing = the card type's default. */
  defaultTemplateId?: string | null;
  /** Name of the "no choice" entry of the template picker. */
  defaultLabel?: string;
  /** Which side is shown, for labels ("front" when missing). */
  side?: "front" | "back";
  /** The version shown, when it is not the main card. */
  versionName?: string;
  /** Shown under the card in every mode (the back side switch). */
  footer?: ReactNode;
}

export function CardPreview({ snap, draft, card, templateChoice, onTemplateChoice, layout, onLayout, readOnly, onUpdated, mode = "full", onOpenDesigner, defaultTemplateId, defaultLabel, side = "front", versionName, footer }: Props) {
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const ty = cardType(snap, draft.cardTypeId);
  const typeDefault = defaultTemplateId !== undefined ? defaultTemplateId : ty?.data.templateId ?? null;
  // Same template as saved: keep the pinned version. Otherwise the latest.
  const savedEffective = card ? card.templateId ?? cardType(snap, card.cardTypeId)?.data.templateId ?? null : null;
  const effective = templateChoice ?? typeDefault;
  const pinned = card && savedEffective === effective ? card.templateVersion : null;
  const t = effective ? templateForCard({ cardTypeId: draft.cardTypeId, templateId: effective, templateVersion: pinned }, snap) : null;
  const sideLabel = side === "back" ? "Back side" : versionName ? `Version ${versionName}` : null;
  const info = t ? snap.templateInfo.find((i) => i.id === t.templateId) : undefined;
  const outdated = !!(t && info && card && savedEffective === effective && t.version < info.latestVersion);
  const preview: CardLike = { ...draft, layout };

  async function update() {
    if (!t || !info || !card) return;
    setBusy(true);
    setError(null);
    try {
      await api.applyTemplateVersion(t.templateId, info.latestVersion, [card.id]);
      onUpdated();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }

  async function exportImage() {
    if (!t) return;
    setError(null);
    setMessage(null);
    try {
      const out = await exportCardPng(t.data, preview, snap, `${draft.name || "card"}${side === "back" ? " (back)" : ""}.png`);
      if (out) setMessage(`Saved ${out}.`);
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  const set = (id: string, patch: Partial<LayoutOverride>) => {
    const next = { ...(layout[id] ?? {}), ...patch };
    const clean = Object.fromEntries(Object.entries(next).filter(([, v]) => v !== null && v !== undefined)) as LayoutOverride;
    const all = { ...layout };
    if (Object.keys(clean).length) all[id] = clean;
    else delete all[id];
    onLayout(all);
  };

  const adjust = t && (
    <>
            <p className="muted small">These changes apply to this card only and are kept when the template is updated.</p>
            <table className="table compact">
              <tbody>
                {t.data.components
                  .slice()
                  .reverse()
                  .map((c) => {
                    const o = layout[c.id] ?? {};
                    return (
                      <tr key={c.id}>
                        <td>{c.name || c.id}</td>
                        <td className="nowrap">
                          <label className="check">
                            <input type="checkbox" aria-label={`Hide ${c.name || c.id}`} checked={o.hidden === true} disabled={readOnly} onChange={(e) => set(c.id, { hidden: e.target.checked ? true : null })} />
                            Hide
                          </label>
                          {(c.kind === "text" || c.kind === "keywords") && (
                            <label className="inline">
                              Size
                              <input
                                type="number"
                                className="narrow"
                                aria-label={`Text size of ${c.name || c.id}`}
                                min={1}
                                max={1000}
                                placeholder={String(c.font.size)}
                                value={o.fontSize ?? ""}
                                disabled={readOnly}
                                onChange={(e) => set(c.id, { fontSize: e.target.value ? Number(e.target.value) : null })}
                              />
                            </label>
                          )}
                          {c.kind === "image" && (
                            <span className="inline">
                              <label className="inline">
                                Zoom
                                <input
                                  type="range"
                                  aria-label={`Zoom of ${c.name || c.id}`}
                                  min={1}
                                  max={4}
                                  step={0.05}
                                  value={o.crop?.zoom ?? c.crop.zoom}
                                  disabled={readOnly}
                                  onChange={(e) => set(c.id, { crop: { ...(o.crop ?? c.crop), zoom: Number(e.target.value) } })}
                                />
                              </label>
                              <label className="inline">
                                Left–right
                                <input type="range" aria-label={`Horizontal position of ${c.name || c.id}`} min={0} max={1} step={0.01} value={o.crop?.x ?? c.crop.x} disabled={readOnly} onChange={(e) => set(c.id, { crop: { ...(o.crop ?? c.crop), x: Number(e.target.value) } })} />
                              </label>
                              <label className="inline">
                                Up–down
                                <input type="range" aria-label={`Vertical position of ${c.name || c.id}`} min={0} max={1} step={0.01} value={o.crop?.y ?? c.crop.y} disabled={readOnly} onChange={(e) => set(c.id, { crop: { ...(o.crop ?? c.crop), y: Number(e.target.value) } })} />
                              </label>
                            </span>
                          )}
                          {Object.keys(o).length > 0 && (
                            <button type="button" className="link" disabled={readOnly} onClick={() => set(c.id, { hidden: null, fontSize: null, crop: null, text: null })}>
                              Reset
                            </button>
                          )}
                        </td>
                      </tr>
                    );
                  })}
              </tbody>
            </table>
    </>
  );

  const face = t && (
    <LivingCard template={t.data} card={preview}>
      <CardSvg template={t.data} card={preview} ctx={screenCtx(snap)} width="100%" className="preview-face" />
    </LivingCard>
  );

  if (mode === "simple") {
    return (
      <aside className="panel stack card-preview" aria-label="Card preview">
        {t ? (
          <>
            {face}
            <div className="row wrap small">
              <span className="muted">
                {sideLabel && `${sideLabel}: `}
                {snap.templates.find((x) => x.id === t.templateId)?.name}, version {t.version}
              </span>
              <span className="spacer" />
              {onOpenDesigner && (
                <button type="button" className="link" onClick={onOpenDesigner}>
                  Change the look
                </button>
              )}
            </div>
          </>
        ) : (
          <p className="muted small">
            No template yet.{" "}
            {onOpenDesigner && (
              <button type="button" className="link" onClick={onOpenDesigner}>
                Pick one in the Designer tab
              </button>
            )}
          </p>
        )}
        {footer}
      </aside>
    );
  }

  return (
    <aside className={`panel stack card-preview ${mode === "designer" ? "designer-preview" : ""}`} aria-label="Card preview">
      <label>
        Template
        <select aria-label="Template" value={templateChoice ?? ""} disabled={readOnly} onChange={(e) => onTemplateChoice(e.target.value || null)}>
          <option value="">
            {defaultLabel ?? "Card type default"}
            {typeDefault ? ` (${snap.templates.find((x) => x.id === typeDefault)?.name ?? "missing"})` : " (none)"}
          </option>
          {snap.templates.map((x) => (
            <option key={x.id} value={x.id}>
              {x.name}
            </option>
          ))}
        </select>
      </label>
      {t ? (
        <>
          {face}
          <div className="row wrap small">
            <span className="muted">
              {sideLabel && `${sideLabel}: `}
              {snap.templates.find((x) => x.id === t.templateId)?.name}, version {t.version}
            </span>
            {outdated && (
              <button type="button" className="link" disabled={busy || readOnly} onClick={() => void update()}>
                Update to version {info!.latestVersion}
              </button>
            )}
            <span className="spacer" />
            <button type="button" onClick={() => void exportImage()}>
              Save as PNG
            </button>
          </div>
          {!card && templateChoice === null && typeDefault && <p className="muted small">New cards use the latest version of their template.</p>}
          {mode === "designer" ? (
            <section className="stack" aria-label="Adjust this card">
              <h3>Adjust this card</h3>
              {adjust}
            </section>
          ) : (
            <details>
              <summary>Adjust this card</summary>
              {adjust}
            </details>
          )}
        </>
      ) : (
        <p className="muted small">
          No template. Pick one above, or set a default {side === "back" ? "back template" : "template"} for {ty?.name ?? "this card type"} in Game setup. Templates are made in <a href="#/templates">Templates</a>.
        </p>
      )}
      {footer}
      {message && <Notice kind="success">{message}</Notice>}
      {error && <Notice kind="error">{error}</Notice>}
    </aside>
  );
}
