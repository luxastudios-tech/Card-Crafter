// The Addons screen: addons installed in this project, and the install
// wizard (Details → Choices → Preview → Install). Every step asks the core;
// the preview runs the real install and rolls it back.
import { useCallback, useEffect, useState } from "react";
import { Link, Navigate } from "react-router-dom";
import { api, errorMessage } from "../api/client";
import { dialogs } from "../api/dialogs";
import type { InstallOptions, InstallPlan, InstallReport, InstalledAddon, NameChoice } from "../api/types";
import { AddonDetails, InstallSummary } from "../addons/AddonDetails";
import { ConfirmDialog, Modal, Notice, PageHeader, Section, formatDate } from "../components/ui";
import { reloadEffectLibrary } from "../effects/library";
import { useApp } from "../state/AppContext";

const CHOICE_LABELS: Record<NameChoice, string> = {
  rename: "Add the addon's version under a new name",
  useExisting: "Use the one already in this project",
  replace: "Replace the project's one with the addon's",
};

type Step = "details" | "choices" | "preview" | "done";

const defaultOptions = (plan: InstallPlan): InstallOptions => ({
  includeCards: false,
  rules: "keep",
  names: Object.fromEntries(plan.conflicts.map((c) => [c.itemKey, c.default])),
  confirmed: false,
});

function needsConfirmation(o: InstallOptions): boolean {
  return o.rules === "replace" || Object.values(o.names).includes("replace");
}

function InstallWizard({ path, plan, onClose, onInstalled }: { path: string; plan: InstallPlan; onClose: () => void; onInstalled: () => void }) {
  const [step, setStep] = useState<Step>("details");
  const [options, setOptions] = useState<InstallOptions>(() => defaultOptions(plan));
  const [preview, setPreview] = useState<InstallReport | null>(null);
  const [result, setResult] = useState<InstallReport | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const blocked = plan.blockers.length > 0;
  const hasCards = (plan.report.counts.cards ?? 0) > 0;
  const hasChoices = plan.conflicts.length > 0 || plan.rulesConflict || hasCards;

  const runPreview = async () => {
    setBusy(true);
    setError(null);
    try {
      setPreview(await api.previewAddonInstall(path, { ...options, confirmed: true }));
      setStep("preview");
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const install = async () => {
    setConfirming(false);
    setBusy(true);
    setError(null);
    try {
      setResult(await api.installAddon(path, { ...options, confirmed: needsConfirmation(options) }));
      setStep("done");
      onInstalled();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const name = plan.report.manifest?.name ?? "addon";
  return (
    <Modal title={`Install ${name}`} onClose={onClose}>
      <ol className="row small muted" aria-label="Install steps">
        {(["details", "choices", "preview", "done"] as Step[]).map((s) => (
          <li key={s} aria-current={s === step ? "step" : undefined} className={s === step ? "strong" : undefined}>
            {{ details: "Details", choices: "Choices", preview: "Preview", done: "Installed" }[s]}
          </li>
        ))}
      </ol>
      <div className="modal-body stack">
        {step === "details" && (
          <>
            <AddonDetails report={plan.report} />
            {blocked && (
              <Notice kind="error">
                This addon cannot be installed into this project:
                <ul>
                  {plan.blockers.map((b) => (
                    <li key={b}>{b}</li>
                  ))}
                </ul>
              </Notice>
            )}
          </>
        )}
        {step === "choices" && (
          <>
            {plan.conflicts.length > 0 && (
              <fieldset className="stack">
                <legend>These names are already used in this project</legend>
                {plan.conflicts.map((c) => (
                  <label key={c.itemKey}>
                    {c.message}
                    <select
                      aria-label={`Choice for ${c.kind} ${c.name}`}
                      value={options.names[c.itemKey] ?? c.default}
                      onChange={(e) => setOptions({ ...options, names: { ...options.names, [c.itemKey]: e.target.value as NameChoice } })}
                    >
                      {c.choices.map((ch) => (
                        <option key={ch} value={ch}>
                          {CHOICE_LABELS[ch]}
                        </option>
                      ))}
                    </select>
                  </label>
                ))}
              </fieldset>
            )}
            {plan.rulesConflict && (
              <fieldset className="stack">
                <legend>Game rules</legend>
                <label className="check">
                  <input type="radio" name="rules" checked={options.rules === "keep"} onChange={() => setOptions({ ...options, rules: "keep" })} />
                  Keep this project's rules
                </label>
                <label className="check">
                  <input type="radio" name="rules" checked={options.rules === "replace"} onChange={() => setOptions({ ...options, rules: "replace" })} />
                  Use the addon's rules instead
                </label>
              </fieldset>
            )}
            {hasCards && (
              <label className="check">
                <input type="checkbox" checked={options.includeCards} onChange={(e) => setOptions({ ...options, includeCards: e.target.checked })} />
                Also add the addon's {plan.report.counts.cards} sample cards
              </label>
            )}
          </>
        )}
        {step === "preview" && preview && (
          <>
            <p>This is what installing will do. Nothing has changed yet.</p>
            <InstallSummary report={preview} />
            {needsConfirmation(options) && <Notice kind="warning">Some of your choices replace things in this project. You'll be asked to confirm.</Notice>}
          </>
        )}
        {step === "done" && result && (
          <>
            <Notice kind="success">
              {result.name} {result.version} is installed.
            </Notice>
            <InstallSummary report={result} />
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
            {step === "choices" && <button onClick={() => setStep("details")}>Back</button>}
            {step === "preview" && <button onClick={() => setStep(hasChoices ? "choices" : "details")}>Back</button>}
            {step === "details" && (
              <button className="primary" disabled={blocked || busy} onClick={() => (hasChoices ? setStep("choices") : void runPreview())}>
                Next
              </button>
            )}
            {step === "choices" && (
              <button className="primary" disabled={busy} onClick={() => void runPreview()}>
                {busy ? "Checking…" : "Preview"}
              </button>
            )}
            {step === "preview" && (
              <button className="primary" disabled={busy} onClick={() => (needsConfirmation(options) ? setConfirming(true) : void install())}>
                {busy ? "Installing…" : "Install"}
              </button>
            )}
          </>
        )}
      </div>
      {confirming && (
        <ConfirmDialog
          title="Replace project content?"
          message="Your choices replace items or rules in this project with the addon's. A backup is saved first."
          confirmLabel="Replace and install"
          danger
          onConfirm={() => void install()}
          onCancel={() => setConfirming(false)}
        />
      )}
    </Modal>
  );
}

export function Addons() {
  const { project } = useApp();
  const [installed, setInstalled] = useState<InstalledAddon[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [wizard, setWizard] = useState<{ path: string; plan: InstallPlan } | null>(null);
  const [busy, setBusy] = useState(false);

  const load = useCallback(async () => {
    try {
      setInstalled(await api.installedAddons());
    } catch (e) {
      setError(errorMessage(e));
    }
  }, []);
  useEffect(() => {
    if (project) void load();
  }, [load, project]);

  if (!project) return <Navigate to="/projects" replace />;

  const choose = async () => {
    setError(null);
    const path = await dialogs.pickAddon();
    if (!path) return;
    setBusy(true);
    try {
      setWizard({ path, plan: await api.planAddonInstall(path) });
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <PageHeader
        title="Addons"
        subtitle="Addons bring ready-made card types, templates, elements, rules and more. Installing never changes anything until you confirm the preview."
        actions={
          <>
            <Link to="/addons/export" className="button-link">
              Export as addon…
            </Link>
            <button className="primary" disabled={busy || project.readOnly} onClick={() => void choose()}>
              Install addon…
            </button>
          </>
        }
      />
      {error && (
        <Notice kind="error" onDismiss={() => setError(null)}>
          {error}
        </Notice>
      )}
      <Section title="Installed in this project">
        {installed === null ? (
          <p className="muted">Loading…</p>
        ) : installed.length === 0 ? (
          <p className="muted">No addons yet. Choose a .cfaddon file to install one.</p>
        ) : (
          <table className="table" aria-label="Installed addons">
            <thead>
              <tr>
                <th>Addon</th>
                <th>Version</th>
                <th>Kind</th>
                <th>Items</th>
                <th>Installed</th>
              </tr>
            </thead>
            <tbody>
              {installed.map((a) => (
                <tr key={a.id}>
                  <td>
                    <strong>{a.name}</strong>
                    {a.author && <span className="muted"> · by {a.author}</span>}
                    <div className="muted small mono">{a.id}</div>
                  </td>
                  <td>{a.version}</td>
                  <td>{a.type === "game" ? "Game" : "Pack"}</td>
                  <td>
                    {a.items}
                    {a.edited > 0 && <span className="muted"> ({a.edited} changed by you)</span>}
                  </td>
                  <td>{formatDate(a.installedAt)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </Section>
      {wizard && (
        <InstallWizard
          path={wizard.path}
          plan={wizard.plan}
          onClose={() => setWizard(null)}
          onInstalled={() => {
            reloadEffectLibrary();
            void load();
          }}
        />
      )}
    </>
  );
}
