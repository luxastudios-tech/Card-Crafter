// In the template designer: what this template follows, what is its own, and
// the variations that follow it. Shows one quiet button for all others.
import { useCallback, useEffect, useMemo, useState } from "react";
import { Link } from "react-router-dom";
import { errorMessage } from "../api/client";
import { looksApi, type FamilyLink } from "../api/looks";
import type { Component, SetupItem, SetupSnapshot, TemplateData, TemplateVersion } from "../api/types";
import { ConfirmDialog, Modal, Notice } from "../components/ui";
import { ownParts } from "./families";
import { FamilyDialog } from "./FamilyDialogs";

export function FamilyBar({
  item,
  doc,
  snap,
  selection,
  dirty,
  readOnly,
  asked,
  onAsked,
  onPick,
  onReset,
  onUpdated,
}: {
  item: SetupItem<TemplateData>;
  doc: TemplateData;
  snap: SetupSnapshot;
  selection: string[];
  /** Unsaved changes: taking the base's changes over would replace them. */
  dirty: boolean;
  readOnly: boolean;
  /** A version was just published: offer the variations its changes. */
  asked: boolean;
  onAsked: () => void;
  onPick: (id: string) => void;
  /** Put these layers back to how the base has them. */
  onReset: (layers: Component[]) => void;
  /** This template itself got a new version. */
  onUpdated: () => void;
}) {
  const [links, setLinks] = useState<FamilyLink[]>([]);
  const [base, setBase] = useState<TemplateVersion | null>(null);
  const [updating, setUpdating] = useState(false);
  const [following, setFollowing] = useState(false);
  const [stopping, setStopping] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      const [l, b] = await Promise.all([looksApi.templateFamilies(), looksApi.variationBase(item.id)]);
      setLinks(l);
      setBase(b);
      return l;
    } catch (e) {
      setError(errorMessage(e));
      return [];
    }
  }, [item.id]);
  useEffect(() => {
    void load();
  }, [load]);
  useEffect(() => {
    if (!asked) return;
    void load().then((l) => {
      if (l.some((x) => x.baseId === item.id && x.baseVersion < x.latestBaseVersion)) setUpdating(true);
      onAsked();
    });
  }, [asked, item.id, load, onAsked]);

  const own = useMemo(() => (base ? ownParts(doc, base.data) : null), [doc, base]);
  const link = links.find((l) => l.templateId === item.id);
  const mine = links.filter((l) => l.baseId === item.id);
  const nameOf = (id: string) => snap.templates.find((t) => t.id === id)?.name ?? "a deleted template";

  async function follow(baseId: string | null) {
    setFollowing(false);
    setStopping(false);
    try {
      await looksApi.followTemplate(item.id, baseId);
      await load();
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  const back = own?.changed.filter((c) => selection.includes(c.id)) ?? [];
  const candidates = snap.templates.filter((t) => t.id !== item.id && !links.some((l) => l.templateId === t.id) && snap.templateInfo.some((i) => i.id === t.id && i.latestVersion > 0));
  const behind = mine.filter((l) => l.baseVersion < l.latestBaseVersion).length;
  return (
    <>
      {error && (
        <Notice kind="error" onDismiss={() => setError(null)}>
          {error}
        </Notice>
      )}
      {link && own && (
        <section className="family-bar" aria-label="Template family">
          <span>
            Variation of <Link to={`/templates/${link.baseId}`}>{nameOf(link.baseId)}</Link>.{" "}
            {own.changed.length + own.added.length + own.removed.length === 0 && !own.card ? (
              "It looks the same so far."
            ) : (
              <>
                Its own:{" "}
                {[
                  ...(own.card ? [<span key="$card">the card itself</span>] : []),
                  ...[...own.changed, ...own.added].map((c) => (
                    <button key={c.id} type="button" className="link" onClick={() => onPick(c.id)}>
                      {c.name || c.id}
                    </button>
                  )),
                  ...own.removed.map((c) => <span key={`-${c.id}`}>{c.name || c.id} (removed)</span>),
                ].flatMap((x, i) => (i ? [", ", x] : [x]))}
                .
              </>
            )}
          </span>
          <span className="spacer" />
          {link.baseVersion < link.latestBaseVersion && (
            <button type="button" disabled={readOnly || dirty} title={dirty ? "Save your changes first" : undefined} onClick={() => setUpdating(true)}>
              Take its changes over…
            </button>
          )}
          <button type="button" disabled={readOnly || !back.length} title="Make the selected layers look like the base's again" onClick={() => onReset(back.map((c) => base!.data.components.find((b) => b.id === c.id)!))}>
            Reset selected to base
          </button>
          <button type="button" className="link" disabled={readOnly} onClick={() => setStopping(true)}>
            Stop following
          </button>
        </section>
      )}
      {mine.length > 0 && (
        <section className="family-bar" aria-label="Template family">
          <span>
            Variations:{" "}
            {mine.map((l, i) => (
              <span key={l.templateId}>
                {i > 0 && ", "}
                <Link to={`/templates/${l.templateId}`}>{nameOf(l.templateId)}</Link>
              </span>
            ))}
            . {behind ? `${behind} ${behind === 1 ? "is" : "are"} behind this template.` : "They follow what you publish here."}
          </span>
          <span className="spacer" />
          {behind > 0 && (
            <button type="button" disabled={readOnly} onClick={() => setUpdating(true)}>
              Update variations…
            </button>
          )}
        </section>
      )}
      {!link && !mine.length && candidates.length > 0 && !readOnly && (
        <p className="muted small family-start">
          <button type="button" className="link" onClick={() => setFollowing(true)}>
            Follow another template…
          </button>
        </p>
      )}
      {updating && (
        <FamilyDialog
          baseId={link?.baseId ?? item.id}
          only={link ? item.id : undefined}
          snap={snap}
          onClose={() => setUpdating(false)}
          onApplied={() => {
            void load();
            if (link) onUpdated();
          }}
        />
      )}
      {following && <FollowDialog name={item.name} options={candidates} onClose={() => setFollowing(false)} onFollow={(id) => void follow(id)} />}
      {stopping && link && (
        <ConfirmDialog
          title={`Stop following ${nameOf(link.baseId)}?`}
          message={<p>This template keeps its look. Later changes to {nameOf(link.baseId)} no longer reach it.</p>}
          confirmLabel="Stop following"
          onConfirm={() => void follow(null)}
          onCancel={() => setStopping(false)}
        />
      )}
    </>
  );
}

function FollowDialog({ name, options, onClose, onFollow }: { name: string; options: SetupItem<TemplateData>[]; onClose: () => void; onFollow: (id: string) => void }) {
  const [id, setId] = useState(options[0].id);
  return (
    <Modal title="Follow another template" onClose={onClose}>
      <p>{name} keeps its look. From now on it can take over what changes in the template it follows, except in the parts that are different here.</p>
      <label>
        Template to follow
        <select aria-label="Template to follow" value={id} onChange={(e) => setId(e.target.value)}>
          {options.map((t) => (
            <option key={t.id} value={t.id}>
              {t.name}
            </option>
          ))}
        </select>
      </label>
      <div className="modal-actions">
        <button onClick={onClose}>Cancel</button>
        <button className="primary" onClick={() => onFollow(id)}>
          Follow
        </button>
      </div>
    </Modal>
  );
}
