// The Addons screen: addons installed in this project, the install wizard
// (Details → Choices → Preview → Install), and Update / Remove for installed
// addons. Every step asks the core; previews run the real operation and roll
// it back. Choosing a file whose addon is already installed opens the update.
import { useCallback, useEffect, useState } from "react";
import { Link, Navigate } from "react-router-dom";
import { api, errorMessage } from "../api/client";
import { dialogs } from "../api/dialogs";
import type { InstallOptions, InstallPlan, InstallReport, InstalledAddon, NameChoice, RemovalReport, UpdatePlan } from "../api/types";
import { AddonDetails, InstallSummary } from "../addons/AddonDetails";
import { RemoveAddonDialog, UpdateWizard } from "../addons/UpdateWizard";
import { ConfirmDialog, Modal, Notice, PageHeader, Section, formatDate } from "../components/ui";
import { reloadEffectLibrary } from "../effects/library";
import { useApp } from "../state/AppContext";

const CHOICE_LABELS: Record<NameChoice, string> = {
  rename: "Add the addon's version under a new name",
  useExisting: "Use the one already in this project",
  replace: "Replace the project's one with the addon's",
};

/** The built-in demo content; it is removed from Game setup, with its own preview. */
const DEMO_ADDON_ID = "cardforge.demo";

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
  const [updating, setUpdating] = useState<{ path: string; plan: UpdatePlan } | null>(null);
  const [removing, setRemoving] = useState<RemovalReport | null>(null);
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

  const isInstalled = (id: string | undefined) => !!id && (installed ?? []).some((a) => a.id === id);

  const choose = async () => {
    setError(null);
    const path = await dialogs.pickAddon();
    if (!path) return;
    setBusy(true);
    try {
      const plan = await api.planAddonInstall(path);
      if (isInstalled(plan.report.manifest?.id)) {
        setUpdating({ path, plan: await api.planAddonUpdate(path) });
      } else {
        setWizard({ path, plan });
      }
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const chooseUpdate = async (addon: InstalledAddon) => {
    setError(null);
    const path = await dialogs.pickAddon();
    if (!path) return;
    setBusy(true);
    try {
      const plan = await api.planAddonUpdate(path);
      const id = plan.report.manifest?.id;
      if (id && id !== addon.id) {
        setError(`That file is ${plan.report.manifest?.name ?? id} (${id}), not ${addon.name}. Choose a newer file of ${addon.name}.`);
      } else {
        setUpdating({ path, plan });
      }
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const chooseRemove = async (addon: InstalledAddon) => {
    setError(null);
    setBusy(true);
    try {
      setRemoving(await api.addonRemovalPreview(addon.id));
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const changed = () => {
    reloadEffectLibrary();
    void load();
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
                <th aria-label="Actions" />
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
                  <td className="row">
                    {a.id === DEMO_ADDON_ID ? (
                      <Link to="/setup" className="small">
                        Remove it in Game setup
                      </Link>
                    ) : (
                      <>
                        <button disabled={busy || project.readOnly} aria-label={`Update ${a.name}`} onClick={() => void chooseUpdate(a)}>
                          Update…
                        </button>
                        <button disabled={busy || project.readOnly} aria-label={`Remove ${a.name}`} onClick={() => void chooseRemove(a)}>
                          Remove…
                        </button>
                      </>
                    )}
                  </td>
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
          onInstalled={changed}
        />
      )}
      {updating && <UpdateWizard path={updating.path} plan={updating.plan} onClose={() => setUpdating(null)} onUpdated={changed} />}
      {removing && <RemoveAddonDialog preview={removing} onClose={() => setRemoving(null)} onRemoved={changed} />}
    </>
  );
}
