// Template families: making a variation of a template, and taking a base's
// changes over into its variations after seeing what they do.
import { useEffect, useState } from "react";
import { api, errorMessage } from "../api/client";
import { looksApi, type VariationUpdate } from "../api/looks";
import type { SetupItem, SetupSnapshot, TemplateData } from "../api/types";
import { Modal, Notice } from "../components/ui";
import { screenCtx } from "../render/CardFace";
import { CardSvg } from "../render/CardSvg";
import { clashText } from "./families";
import { fitFrame, frameFields } from "./frames";
import { normalizeTemplate, sampleCard } from "./model";
import { UpdateDialog } from "./UpdateDialog";

/** The template as its newest published version has it. */
export const latestData = (t: SetupItem<TemplateData>, snap: SetupSnapshot): TemplateData => {
  const latest = snap.templateInfo.find((i) => i.id === t.id)?.latestVersion;
  return snap.templateVersions.find((v) => v.templateId === t.id && v.version === latest)?.data ?? t.data;
};

/** A sample card to draw a template with: of a type that uses it, when there is one. */
const cardFor = (id: string, snap: SetupSnapshot) => sampleCard(snap, snap.cardTypes.find((t) => t.data.templateId === id) ?? snap.cardTypes[0]);

export function NewVariationDialog({ base, snap, onClose, onCreated }: { base: SetupItem<TemplateData>; snap: SetupSnapshot; onClose: () => void; onCreated: (id: string) => void }) {
  const [name, setName] = useState("");
  const [typeId, setTypeId] = useState("");
  const [setDefault, setSetDefault] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const ty = snap.cardTypes.find((t) => t.id === typeId);
  const start = normalizeTemplate(latestData(base, snap));
  const { data, unmatched } = ty ? fitFrame(start, frameFields(snap, base.id), ty) : { data: start, unmatched: [] };

  async function create() {
    setError(null);
    setBusy(true);
    try {
      const out = await looksApi.createVariation(base.id, name.trim(), data);
      if (ty && setDefault) await api.saveSetupItem("cardType", { id: ty.id, name: ty.name, data: { ...ty.data, templateId: out.id } });
      onCreated(out.id);
    } catch (e) {
      setError(errorMessage(e));
      setBusy(false);
    }
  }
  return (
    <Modal title={`New variation of ${base.name}`} onClose={onClose}>
      <p>
        A variation starts out looking like {base.name}. Change only what should be different. When {base.name} changes later, its variations can take the change over and keep what is their own.
      </p>
      <label>
        Name
        <input aria-label="Name" value={name} maxLength={60} onChange={(e) => setName(e.target.value)} placeholder="e.g. Boss frame" />
      </label>
      <label>
        Made for
        <select aria-label="Made for" value={typeId} onChange={(e) => setTypeId(e.target.value)}>
          <option value="">The same cards as {base.name}</option>
          {snap.cardTypes.map((t) => (
            <option key={t.id} value={t.id}>
              {t.name}
            </option>
          ))}
        </select>
      </label>
      {ty && unmatched.length > 0 && (
        <p className="muted small">
          {ty.name} has no field for {unmatched.join(", ")}. {unmatched.length === 1 ? "That layer starts" : "Those layers start"} hidden.
        </p>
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

/**
 * The variations of `baseId` that are behind it (or just `only`), before and
 * after. Afterwards the cards on older versions can be reviewed one variation
 * at a time.
 */
export function FamilyDialog({ baseId, only, snap: first, onClose, onApplied }: { baseId: string; only?: string; snap: SetupSnapshot; onClose: () => void; onApplied: (ids: string[]) => void }) {
  const [snap, setSnap] = useState(first);
  const [list, setList] = useState<VariationUpdate[] | null>(null);
  const [chosen, setChosen] = useState<Set<string>>(new Set());
  const [done, setDone] = useState<string[] | null>(null);
  const [reviewing, setReviewing] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const base = snap.templates.find((t) => t.id === baseId);

  useEffect(() => {
    let off = false;
    looksApi
      .variationUpdates(baseId)
      .then((all) => {
        if (off) return;
        const mine = only ? all.filter((v) => v.templateId === only) : all;
        setList(mine);
        setChosen(new Set(mine.map((v) => v.templateId)));
      })
      .catch((e) => !off && setError(errorMessage(e)));
    return () => {
      off = true;
    };
  }, [baseId, only]);

  async function apply() {
    setBusy(true);
    setError(null);
    try {
      const ids = await looksApi.updateVariations(baseId, [...chosen]);
      setSnap(await api.getSetup());
      setDone(ids);
      onApplied(ids);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }
  const info = (id: string) => snap.templateInfo.find((i) => i.id === id);
  const reviewed = reviewing ? info(reviewing) : undefined;
  if (reviewing && reviewed) {
    const back = () => {
      setReviewing(null);
      void api.getSetup().then(setSnap, (e) => setError(errorMessage(e)));
    };
    return <UpdateDialog templateId={reviewing} version={reviewed.latestVersion} snap={snap} onClose={back} onApplied={back} />;
  }

  if (done) {
    const waiting = done.filter((id) => (info(id)?.outdatedCount ?? 0) > 0);
    return (
      <Modal title="Variations updated" onClose={onClose}>
        <p>
          {done.map((id) => snap.templates.find((t) => t.id === id)?.name).join(", ")} {done.length === 1 ? "has" : "have"} the changes of {base?.name}.{" "}
          {waiting.length > 0 ? "Cards keep their current look until you update them too." : "No card needs updating."}
        </p>
        {waiting.length > 0 && (
          <ul aria-label="Cards on earlier versions">
            {waiting.map((id) => {
              const n = info(id)!.outdatedCount;
              const name = snap.templates.find((t) => t.id === id)?.name;
              return (
                <li key={id}>
                  {name}: {n} card{n === 1 ? "" : "s"}{" "}
                  <button className="link" onClick={() => setReviewing(id)} aria-label={`Review cards of ${name}`}>
                    Review update
                  </button>
                </li>
              );
            })}
          </ul>
        )}
        {error && <Notice kind="error">{error}</Notice>}
        <div className="modal-actions">
          <button className="primary" onClick={onClose}>
            Done
          </button>
        </div>
      </Modal>
    );
  }

  const ctx = screenCtx(snap);
  const toggle = (id: string) =>
    setChosen((s) => {
      const n = new Set(s);
      if (!n.delete(id)) n.add(id);
      return n;
    });
  return (
    <Modal title={`Take the changes of ${base?.name ?? "the base"} over?`} onClose={onClose}>
      {!list && !error && <p className="muted">Comparing the templates…</p>}
      {list?.length === 0 && <p>{only ? "This variation has every change already." : "Every variation has the changes already."}</p>}
      {!!list?.length && (
        <>
          <p>Each variation keeps what it changed itself and gets the rest as a new version. Where both changed the same thing, it is listed below.</p>
          <ul className="update-list" aria-label="Variations to update">
            {list.map((u) => (
              <li key={u.templateId}>
                <label className="check">
                  <input type="checkbox" checked={chosen.has(u.templateId)} onChange={() => toggle(u.templateId)} aria-label={`Update ${u.name}`} />
                  <strong>{u.name}</strong>
                </label>
                {u.unchanged ? (
                  <p className="muted small family-note">Nothing here changes: every change of the base is in a part this variation has its own of.</p>
                ) : (
                  <div className="before-after">
                    <CardSvg template={u.before} card={cardFor(u.templateId, snap)} ctx={ctx} width={150} title={`${u.name} now`} />
                    <span aria-hidden>→</span>
                    <CardSvg template={u.after} card={cardFor(u.templateId, snap)} ctx={ctx} width={150} title={`${u.name} afterwards`} />
                  </div>
                )}
                {u.clashes.length > 0 && (
                  <ul className="family-clashes warning-text small" aria-label={`What ${u.name} keeps`}>
                    {u.clashes.map((c, i) => (
                      <li key={i}>{clashText(c)}</li>
                    ))}
                  </ul>
                )}
                {u.hasDraft && <p className="muted small family-note">It has unpublished changes. They are kept, and stay unpublished.</p>}
              </li>
            ))}
          </ul>
        </>
      )}
      {error && <Notice kind="error">{error}</Notice>}
      <div className="modal-actions">
        <button onClick={onClose}>{list?.length ? "Not now" : "Close"}</button>
        {!!list?.length && (
          <button className="primary" disabled={busy || !chosen.size} onClick={() => void apply()}>
            {chosen.size === list.length ? (list.length === 1 ? "Update it" : `Update all ${list.length}`) : `Update selected (${chosen.size})`}
          </button>
        )}
      </div>
    </Modal>
  );
}
