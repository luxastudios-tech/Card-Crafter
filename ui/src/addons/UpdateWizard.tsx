// Updating an installed addon (Changes → Preview → Updated) and removing one.
// The core decides every row; this screen only shows them and passes the
// person's choices back. Previews run the real operation and roll it back.
import { useState } from "react";
import { api, errorMessage } from "../api/client";
import type { RemovalReport, UpdateChoice, UpdateOptions, UpdatePlan, UpdateReport, UpdateRow, UpdateRowStatus } from "../api/types";
import { ConfirmDialog, Modal, Notice } from "../components/ui";

const STATUS_LABELS: Record<UpdateRowStatus, string> = {
  updated: "Updated",
  keptMine: "Your changes kept",
  conflict: "Changed on both sides",
  added: "New",
  removed: "No longer in the addon",
  missing: "You deleted it",
};

export const UPDATE_CHOICE_LABELS: Record<UpdateChoice, string> = {
  keepMine: "Keep mine",
  takeTheirs: "Take the new version",
  keepBoth: "Keep both",
  remove: "Remove it",
  keep: "Keep it as my own item",
  addBack: "Add it back",
  skip: "Leave it deleted",
};

function choiceOf(row: UpdateRow, options: UpdateOptions): UpdateChoice | undefined {
  return options.choices[row.key] ?? row.default;
}

/** True when the choices replace the person's edits or go back a version. */
export function updateNeedsConfirmation(plan: UpdatePlan, options: UpdateOptions): boolean {
  if (plan.downgrade) return true;
  return plan.rows.some(
    (r) =>
      (r.status === "conflict" && choiceOf(r, options) === "takeTheirs") ||
      (r.status === "removed" && r.default === "keep" && choiceOf(r, options) === "remove"),
  );
}

function show(v: unknown): string {
  if (v === undefined) return "—";
  if (typeof v === "string") return v;
  return JSON.stringify(v);
}

/** Side by side: only the fields that differ between the two copies. */
export function Compare({ row }: { row: UpdateRow }) {
  const mine = (row.mine?.data ?? {}) as Record<string, unknown>;
  const theirs = (row.theirs?.data ?? {}) as Record<string, unknown>;
  const keys = Array.from(new Set([...Object.keys(mine), ...Object.keys(theirs)])).filter(
    (k) => JSON.stringify(mine[k]) !== JSON.stringify(theirs[k]),
  );
  const nameDiffers = row.mine && row.theirs && row.mine.name !== row.theirs.name;
  return (
    <table className="table small" aria-label={`Compare ${row.name}`}>
      <thead>
        <tr>
          <th>Field</th>
          <th>Yours</th>
          <th>New version</th>
        </tr>
      </thead>
      <tbody>
        {nameDiffers && (
          <tr>
            <td>name</td>
            <td>{row.mine?.name}</td>
            <td>{row.theirs?.name}</td>
          </tr>
        )}
        {keys.map((k) => (
          <tr key={k}>
            <td>{k}</td>
            <td className="mono">{show(mine[k])}</td>
            <td className="mono">{show(theirs[k])}</td>
          </tr>
        ))}
        {keys.length === 0 && !nameDiffers && (
          <tr>
            <td colSpan={3} className="muted">
              The differences are in linked items only.
            </td>
          </tr>
        )}
      </tbody>
    </table>
  );
}

function Line({ label, items }: { label: string; items: string[] }) {
  if (items.length === 0) return null;
  return (
    <li>
      <strong>{label}:</strong> {items.join(", ")}
    </li>
  );
}

export function UpdateSummary({ report }: { report: UpdateReport }) {
  return (
    <ul className="stack small" aria-label={report.preview ? "Update preview" : "Update result"}>
      <Line label="Updated" items={report.updated} />
      <Line label="Kept" items={report.kept} />
      <Line label="Added" items={report.added} />
      <Line label="Removed" items={report.removed} />
      <Line label="Kept as your own items" items={report.detached} />
      <Line label="Skipped" items={report.skipped} />
      {report.templatesPublished.length > 0 && (
        <li>
          <strong>New template versions:</strong> {report.templatesPublished.join(", ")}. Your cards keep their current look until you
          apply it with Review update on the Templates screen.
        </li>
      )}
      <Line label="Custom effects updated" items={report.effectsUpdated} />
      <Line label="Custom effects added" items={report.effectsAdded} />
      {report.assetsAdded > 0 && (
        <li>
          <strong>Images and fonts added:</strong> {report.assetsAdded}
        </li>
      )}
      {(report.cardsUpdated > 0 || report.cardsAdded > 0) && (
        <li>
          <strong>Sample cards:</strong> {report.cardsUpdated} updated, {report.cardsAdded} added
        </li>
      )}
      {report.rules && <li>{report.rules}</li>}
      {report.warnings.map((w) => (
        <li key={w} className="muted">
          {w}
        </li>
      ))}
      {report.backup && <li className="muted">A backup was saved first: {report.backup}</li>}
    </ul>
  );
}

type Step = "changes" | "preview" | "done";

/**
 * `path` is the new version's file. With `demo`, the new version is the demo
 * content built into this version of CardForge instead, and the update only
 * ever touches demo items the person has not changed.
 */
export function UpdateWizard({
  path,
  demo = false,
  plan,
  onClose,
  onUpdated,
}: {
  path?: string;
  demo?: boolean;
  plan: UpdatePlan;
  onClose: () => void;
  onUpdated: () => void;
}) {
  const [step, setStep] = useState<Step>("changes");
  const [options, setOptions] = useState<UpdateOptions>({ choices: {}, confirmed: false });
  const [open, setOpen] = useState<Record<string, boolean>>({});
  const [preview, setPreview] = useState<UpdateReport | null>(null);
  const [result, setResult] = useState<UpdateReport | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const blocked = plan.blockers.length > 0;
  const name = demo ? "demo content" : (plan.report.manifest?.name ?? "addon");
  const runPreviewCall = (o: UpdateOptions) => (demo ? api.previewDemoUpdate(o) : api.previewAddonUpdate(path ?? "", o));
  const runUpdateCall = (o: UpdateOptions) => (demo ? api.updateDemoContent(o) : api.updateAddon(path ?? "", o));
  const confirm = updateNeedsConfirmation(plan, options);

  const runPreview = async () => {
    setBusy(true);
    setError(null);
    try {
      setPreview(await runPreviewCall({ ...options, confirmed: true }));
      setStep("preview");
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const update = async () => {
    setConfirming(false);
    setBusy(true);
    setError(null);
    try {
      setResult(await runUpdateCall({ ...options, confirmed: confirm }));
      setStep("done");
      onUpdated();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal title={`Update ${name}`} onClose={onClose}>
      <ol className="row small muted" aria-label="Update steps">
        {(["changes", "preview", "done"] as Step[]).map((s) => (
          <li key={s} aria-current={s === step ? "step" : undefined} className={s === step ? "strong" : undefined}>
            {{ changes: "Changes", preview: "Preview", done: "Updated" }[s]}
          </li>
        ))}
      </ol>
      <div className="modal-body stack">
        {step === "changes" && (
          <>
            {demo ? (
              <>
                <p>
                  This project has the demo content from CardForge {plan.fromVersion}. This version of CardForge comes with newer demo content ({plan.toVersion}).
                  {plan.unchanged > 0 && ` ${plan.unchanged} items are the same in both and are not listed.`}
                </p>
                <Notice kind="info">
                  Only demo items you haven&apos;t changed are updated. Anything you edited, and anything you deleted, is left exactly as it is. A backup is
                  saved first.
                </Notice>
              </>
            ) : (
              <p>
                Version {plan.fromVersion} is installed. This file has version {plan.toVersion}.
                {plan.unchanged > 0 && ` ${plan.unchanged} items are the same in both and are not listed.`}
              </p>
            )}
            {plan.downgrade && <Notice kind="warning">This is an older version than the one installed. You'll be asked to confirm.</Notice>}
            {blocked && (
              <Notice kind="error">
                This addon cannot be updated:
                <ul>
                  {plan.blockers.map((b) => (
                    <li key={b}>{b}</li>
                  ))}
                </ul>
              </Notice>
            )}
            {!blocked && plan.rows.length === 0 && <p className="muted">Nothing in this project changes, apart from the version number.</p>}
            {!blocked && plan.rows.length > 0 && (
              <table className="table" aria-label="Update changes">
                <thead>
                  <tr>
                    <th>Item</th>
                    <th>What happens</th>
                    <th>Your choice</th>
                  </tr>
                </thead>
                <tbody>
                  {plan.rows.map((r) => (
                    <tr key={r.key}>
                      <td>
                        <strong>{r.name}</strong>
                        <div className="muted small">{r.kind}</div>
                      </td>
                      <td>
                        <span className="strong">{STATUS_LABELS[r.status]}</span>
                        <div className="small">{r.message}</div>
                        {r.mine && r.theirs && (
                          <button className="link small" aria-expanded={!!open[r.key]} onClick={() => setOpen({ ...open, [r.key]: !open[r.key] })}>
                            {open[r.key] ? "Hide differences" : "Compare"}
                          </button>
                        )}
                        {open[r.key] && <Compare row={r} />}
                      </td>
                      <td>
                        {r.choices.length > 0 ? (
                          <select
                            aria-label={`Choice for ${r.kind} ${r.name}`}
                            value={choiceOf(r, options)}
                            onChange={(e) => setOptions({ ...options, choices: { ...options.choices, [r.key]: e.target.value as UpdateChoice } })}
                          >
                            {r.choices.map((c) => (
                              <option key={c} value={c}>
                                {UPDATE_CHOICE_LABELS[c]}
                              </option>
                            ))}
                          </select>
                        ) : (
                          <span className="muted">—</span>
                        )}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </>
        )}
        {step === "preview" && preview && (
          <>
            <p>This is what updating will do. Nothing has changed yet.</p>
            <UpdateSummary report={preview} />
            {confirm && <Notice kind="warning">Some of your choices replace your own changes. You'll be asked to confirm.</Notice>}
          </>
        )}
        {step === "done" && result && (
          <>
            <Notice kind="success">
              {demo ? `The demo content is updated to ${result.toVersion}.` : `${result.name} is updated to ${result.toVersion}.`}
            </Notice>
            <UpdateSummary report={result} />
          </>
        )}
        {error && <Notice kind="error">{error}</Notice>}
      </div>
      <div className="modal-actions">
        {step === "done" ? (
          <button className="primary" onClick={onClose}>
            Close
          </button>
        ) : (
          <>
            <button onClick={onClose}>Cancel</button>
            {step === "preview" && <button onClick={() => setStep("changes")}>Back</button>}
            {step === "changes" && (
              <button className="primary" disabled={blocked || busy} onClick={() => void runPreview()}>
                {busy ? "Checking…" : "Preview"}
              </button>
            )}
            {step === "preview" && (
              <button className="primary" disabled={busy} onClick={() => (confirm ? setConfirming(true) : void update())}>
                {busy ? "Updating…" : "Update"}
              </button>
            )}
          </>
        )}
      </div>
      {confirming && (
        <ConfirmDialog
          title={plan.downgrade ? "Go back to an older version?" : "Replace your changes?"}
          message="Your choices replace things you changed in this project. A backup is saved first."
          confirmLabel="Update anyway"
          danger
          onConfirm={() => void update()}
          onCancel={() => setConfirming(false)}
        />
      )}
    </Modal>
  );
}

/** Removing an addon: the preview lists what goes and what stays, and why. */
export function RemoveAddonDialog({ preview, onClose, onRemoved }: { preview: RemovalReport; onClose: () => void; onRemoved: () => void }) {
  const [result, setResult] = useState<RemovalReport | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const report = result ?? preview;

  const remove = async () => {
    setBusy(true);
    setError(null);
    try {
      setResult(await api.removeAddon(preview.addonId, true));
      onRemoved();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal title={`Remove ${preview.name}`} onClose={onClose}>
      <div className="modal-body stack">
        {result ? (
          <Notice kind="success">{result.name} is removed from this project.</Notice>
        ) : (
          <p>
            Removing deletes what the addon added, unless you changed it or something still uses it. Nothing has changed yet, and a backup is
            saved first.
          </p>
        )}
        <ul className="stack small" aria-label={result ? "Removal result" : "Removal preview"}>
          <Line label={result ? "Removed" : "Will be removed"} items={report.removed} />
          <Line label={result ? "Kept" : "Will be kept"} items={report.kept} />
          {report.rulesRemoved && <li>The game rules {result ? "were" : "will be"} removed.</li>}
          <Line label="Custom effects removed" items={report.effectsRemoved} />
          {report.assetsRemoved > 0 && (
            <li>
              <strong>Images and fonts removed:</strong> {report.assetsRemoved}
            </li>
          )}
          {report.backup && <li className="muted">A backup was saved first: {report.backup}</li>}
        </ul>
        {error && <Notice kind="error">{error}</Notice>}
      </div>
      <div className="modal-actions">
        {result ? (
          <button className="primary" onClick={onClose}>
            Close
          </button>
        ) : (
          <>
            <button onClick={onClose}>Cancel</button>
            <button className="danger" disabled={busy} onClick={() => void remove()}>
              {busy ? "Removing…" : "Remove addon"}
            </button>
          </>
        )}
      </div>
    </Modal>
  );
}
