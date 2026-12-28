import { useCallback, useEffect, useState } from "react";
import { reloadEffectLibrary } from "../effects/library";
import { api, errorMessage } from "../api/client";
import { dialogs } from "../api/dialogs";
import type { EffectRegistry, RevealTarget, SettingsPatch, Theme } from "../api/types";
import { Notice, PageHeader, Section } from "../components/ui";
import { useApp } from "../state/AppContext";
import { TermsDialog } from "../terms/Terms";
import { GuideSettingsSection } from "../guide/GuideInvite";
import { PluginsPanel } from "../plugins/PluginsPanel";
import { SoundSettingsPanel } from "../audio/SoundSettingsPanel";

export function Settings() {
  const { config, info, setConfig } = useApp();
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState(false);
  const [terms, setTerms] = useState(false);
  if (!config || !info) return null;

  async function apply(patch: SettingsPatch) {
    setError(null);
    setSaved(false);
    try {
      setConfig(await api.updateSettings(patch));
      setSaved(true);
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  async function chooseFolder(field: "projectsDirectory" | "customEffectsDirectory" | "addonLibraryDirectory" | "framesDirectory", title: string) {
    const folder = await dialogs.pickFolder(title, config![field]);
    if (folder) await apply({ [field]: folder });
  }

  const reveal = (t: RevealTarget) => void api.reveal(t).catch((e) => setError(errorMessage(e)));

  return (
    <>
      <PageHeader title="Settings" subtitle="Saved automatically to your settings file, outside the Homebrew install folder." />
      {error && <Notice kind="error">{error}</Notice>}
      {saved && (
        <Notice kind="success" onDismiss={() => setSaved(false)}>
          Settings saved.
        </Notice>
      )}

      <Section title="Folders">
        <div className="setting-row">
          <div>
            <strong>Projects folder</strong>
            <div className="muted small mono">{config.projectsDirectory}</div>
          </div>
          <div className="actions">
            <button onClick={() => void chooseFolder("projectsDirectory", "Choose projects folder")}>Change…</button>
            <button onClick={() => reveal("projectsDirectory")}>Show</button>
          </div>
        </div>
        <div className="setting-row">
          <div>
            <strong>Custom effects folder</strong>
            <div className="muted small">Drop effect folders here to install them.</div>
            <div className="muted small mono">{config.customEffectsDirectory}</div>
          </div>
          <div className="actions">
            <button onClick={() => void chooseFolder("customEffectsDirectory", "Choose custom effects folder")}>Change…</button>
            <button onClick={() => reveal("customEffects")}>Show</button>
          </div>
        </div>
        <div className="setting-row">
          <div>
            <strong>Addon library folder</strong>
            <div className="muted small">Keep .cfaddon files here to install them, and their dependencies, from the Addons screen.</div>
            <div className="muted small mono">{config.addonLibraryDirectory}</div>
          </div>
          <div className="actions">
            <button onClick={() => void chooseFolder("addonLibraryDirectory", "Choose addon library folder")}>Change…</button>
            <button onClick={() => reveal("addonLibrary")}>Show</button>
          </div>
        </div>
        <div className="setting-row">
          <div>
            <strong>My frames folder</strong>
            <div className="muted small">Card frames you saved to reuse in any project. Copy .cfframe files here to add them.</div>
            <div className="muted small mono">{config.framesDirectory}</div>
          </div>
          <div className="actions">
            <button onClick={() => void chooseFolder("framesDirectory", "Choose frames folder")}>Change…</button>
            <button onClick={() => reveal("frames")}>Show</button>
          </div>
        </div>
      </Section>

      <Section title="Appearance">
        <label className="setting-row">
          <strong>Theme</strong>
          <select value={config.ui.theme} onChange={(e) => void apply({ theme: e.target.value as Theme })} aria-label="Theme">
            <option value="system">Match Windows</option>
            <option value="light">Light</option>
            <option value="dark">Dark</option>
            <option value="homebrew">Homebrew</option>
          </select>
        </label>
      </Section>

      <Section title="Sound">
        <p className="muted small">How loud games' sounds and music play on the test bench and in Game Studio. Saved on this computer. A game chooses its sounds under Game setup › Rules › Sound and music.</p>
        <SoundSettingsPanel />
      </Section>

      <Section title="Backups">
        <label className="setting-row">
          <span>
            <strong>Back up a project each time it is opened</strong>
            <div className="muted small">Copies the database and project.json into the project's backups folder.</div>
          </span>
          <input type="checkbox" checked={config.backups.onOpen} onChange={(e) => void apply({ backupOnOpen: e.target.checked })} aria-label="Back up on open" />
        </label>
        <label className="setting-row">
          <span>
            <strong>Automatic backups to keep per project</strong>
            <div className="muted small">Older automatic backups are removed. Manual, pre-migration and pre-restore backups are always kept.</div>
          </span>
          <input
            type="number"
            min={1}
            max={1000}
            value={config.backups.keep}
            onChange={(e) => {
              const n = Number(e.target.value);
              if (Number.isInteger(n) && n >= 1 && n <= 1000) void apply({ backupsKeep: n });
            }}
            aria-label="Backups to keep"
            className="narrow"
          />
        </label>
      </Section>

      <PluginsPanel />

      <ExtensionsPanel />

      <Section title="Getting started guide">
        <GuideSettingsSection />
      </Section>

      <Section title="About">
        <dl className="facts">
          <dt>Version</dt>
          <dd>{info.version}</dd>
          <dt>Scripting API</dt>
          <dd>{info.scriptingApiVersion}</dd>
          <dt>Settings file</dt>
          <dd className="mono small">{info.configPath}</dd>
          <dt>Logs</dt>
          <dd className="mono small">{info.logDir}</dd>
        </dl>
        <div className="actions">
          <button onClick={() => reveal("config")}>Show settings folder</button>
          <button onClick={() => reveal("logs")}>Show logs</button>
          <button onClick={() => setTerms(true)}>Terms of use</button>
        </div>
        {terms && <TermsDialog onClose={() => setTerms(false)} />}
      </Section>
    </>
  );
}

function ExtensionsPanel() {
  const [registry, setRegistry] = useState<EffectRegistry | null>(null);
  const [error, setError] = useState<string | null>(null);
  const load = useCallback(async () => {
    setError(null);
    try {
      setRegistry(await api.discoverEffects());
      reloadEffectLibrary();
    } catch (e) {
      setError(errorMessage(e));
    }
  }, []);
  useEffect(() => {
    void load();
  }, [load]);

  const counts = registry
    ? (["valid", "incompatible", "invalid"] as const).map((s) => [s, registry.effects.filter((e) => e.status === s).length] as const)
    : [];

  return (
    <Section title="Effect extensions" actions={<button onClick={() => void load()}>Reload</button>}>
      <p className="muted small">
        Homebrew checks official effects, effects bundled in the open project, and your custom effects folder. Effects are validated here; the Effects
        screen of an open project shows them in detail.
      </p>
      {error && <Notice kind="error">{error}</Notice>}
      {registry && (
        <>
          <p>{counts.map(([s, n]) => `${n} ${s}`).join(" · ")}</p>
          {registry.conflicts.map((c) => (
            <Notice key={c.id} kind="warning">
              {c.id} exists {c.folders.length} times ({c.reason}). Using {c.chosen}.
            </Notice>
          ))}
          <table className="table">
            <thead>
              <tr>
                <th>Effect</th>
                <th>Version</th>
                <th>Source</th>
                <th>Status</th>
              </tr>
            </thead>
            <tbody>
              {registry.effects.map((e) => (
                <tr key={e.folder}>
                  <td>
                    <strong>{e.name ?? e.folder.split(/[\\/]/).pop()}</strong>
                    <div className="muted small mono">{e.id ?? "(no id)"}</div>
                    {e.errors.map((m, i) => (
                      <div key={i} className={e.status === "invalid" ? "error small" : "warning-text small"}>
                        {m}
                      </div>
                    ))}
                  </td>
                  <td>{e.version ?? "?"}</td>
                  <td>{e.source}</td>
                  <td>
                    <span className={`badge ${e.status === "valid" ? "good" : e.status === "invalid" ? "bad" : "warning"}`}>{e.status}</span>
                    {e.status === "valid" && !e.active && <div className="muted small">overridden</div>}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </>
      )}
    </Section>
  );
}
