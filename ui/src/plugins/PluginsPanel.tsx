// Settings › Plugins: official plugins, what they need, and what they may do.
import { useCallback, useEffect, useState } from "react";
import { errorMessage } from "../api/client";
import { ConfirmDialog, formatBytes, Notice, Section } from "../components/ui";
import { pluginApi, type InstalledPlugin, type PluginDownload, type PluginList, type PluginManifest, type PluginOffer } from "./pluginApi";

const ACCESS: Record<string, string> = {
  "project.setup": "The open project's setup: card types, elements, keywords, resources and zones",
  "project.cards": "The open project's cards",
};

function size(n: number): string {
  return n >= 1024 ** 3 ? `${(n / 1024 ** 3).toFixed(1)} GB` : formatBytes(n);
}

function Permissions({ of }: { of: PluginManifest }) {
  return (
    <ul className="small">
      <li>Runs a program on this computer, beside Homebrew.</li>
      {(of.access ?? []).map((a) => (
        <li key={a}>Reads: {ACCESS[a] ?? a}.</li>
      ))}
      <li>{of.hosts?.length ? `Uses the internet: ${of.hosts.join(", ")}.` : "Needs no internet to work."}</li>
      {(of.downloads ?? []).map((d) => (
        <li key={d.id}>
          Needs a download: {d.name} ({size(d.size)}). You start it yourself.
        </li>
      ))}
    </ul>
  );
}

function DownloadRow({ plugin, download: d, onChanged }: { plugin: string; download: PluginDownload; onChanged: () => void }) {
  const [bytes, setBytes] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [removing, setRemoving] = useState(false);
  const busy = bytes !== null;

  async function run(work: () => Promise<unknown>) {
    setError(null);
    setBytes(0);
    try {
      await work();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBytes(null);
      onChanged();
    }
  }
  const get = (file: string | null) => run(() => pluginApi.download(plugin, d.id, file, setBytes));
  const fromFile = async () => {
    const f = await pluginApi.pickFile(`Choose the file for ${d.name}`);
    if (f) await get(f);
  };

  return (
    <div className="setting-row">
      <div>
        <strong>{d.name}</strong> <span className="muted small">{size(d.size)}{d.license ? `, ${d.license}` : ""}</span>
        {d.description && <div className="muted small">{d.description}</div>}
        {busy && (
          <div className="collection-progress">
            <progress max={d.size} value={bytes} aria-label={`Download of ${d.name}`} />
            <span className="small">
              {size(bytes)} of {size(d.size)}
            </span>
          </div>
        )}
        {error && <p className="error small" role="alert">{error}</p>}
      </div>
      <div className="actions">
        {busy ? (
          <button onClick={() => void pluginApi.cancelDownload(plugin, d.id)}>Stop</button>
        ) : d.ready ? (
          <>
            <span className="badge good">Downloaded</span>
            <button onClick={() => setRemoving(true)}>Delete</button>
          </>
        ) : (
          <>
            <button className="primary" onClick={() => void get(null)}>
              Download
            </button>
            <button onClick={() => void fromFile()}>Use a file…</button>
          </>
        )}
      </div>
      {removing && (
        <ConfirmDialog
          title={`Delete ${d.name}?`}
          message={`This frees ${size(d.size)}. The plugin needs it to work; you can download it again.`}
          confirmLabel="Delete"
          danger
          onCancel={() => setRemoving(false)}
          onConfirm={() => {
            setRemoving(false);
            void run(() => pluginApi.removeDownload(plugin, d.id));
          }}
        />
      )}
    </div>
  );
}

export function PluginsPanel() {
  const [list, setList] = useState<PluginList | null>(null);
  const [offer, setOffer] = useState<(PluginOffer & { path: string }) | null>(null);
  const [removing, setRemoving] = useState<InstalledPlugin | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [signed, setSigned] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      setList(await pluginApi.list());
    } catch (e) {
      setError(errorMessage(e));
    }
  }, []);
  useEffect(() => {
    void load();
  }, [load]);

  async function act(work: () => Promise<unknown>) {
    setError(null);
    setBusy(true);
    try {
      await work();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
      await load();
    }
  }
  const choose = async () => {
    const path = await pluginApi.pickPlugin();
    if (path) await act(async () => setOffer({ ...(await pluginApi.inspect(path)), path }));
  };
  const sign = async () => {
    const path = await pluginApi.pickPlugin();
    const out = path && (await pluginApi.savePlugin("signed.cfplugin"));
    if (path && out)
      await act(async () => {
        const m = await pluginApi.sign(path, out);
        setSigned(`Signed ${m.name} ${m.version}. The file is ${out}.`);
      });
  };

  return (
    <Section title="Plugins" actions={<button disabled={busy || !list?.ready} onClick={() => void choose()}>Install a plugin…</button>}>
      <p className="muted small">Official plugins add bigger features, such as the creator assistant. They are programs, so Homebrew only runs ones signed by its makers.</p>
      {error && <Notice kind="error">{error}</Notice>}
      {signed && (
        <Notice kind="success" onDismiss={() => setSigned(null)}>
          {signed}
        </Notice>
      )}
      {list?.signer && (
        <div className="setting-row">
          <div>
            <strong>Sign a plugin</strong>
            <div className="muted small">You see this because this computer holds the official Homebrew key. Only sign packages you had built from Homebrew's own source.</div>
          </div>
          <button disabled={busy} onClick={() => void sign()}>
            Sign…
          </button>
        </div>
      )}
      {list && !list.ready && <p className="muted small">There are no official plugins for this version of Homebrew yet.</p>}
      {list?.ready && list.plugins.length === 0 && <p className="muted small">None installed.</p>}
      {list?.plugins.map((p) => {
        const name = p.manifest?.name ?? p.id;
        return (
          <div key={p.id} role="group" aria-label={name}>
            <div className="setting-row">
              <div>
                <strong>{name}</strong> <span className="muted small">{p.version}</span>
                {p.manifest?.description && <div className="muted small">{p.manifest.description}</div>}
                {p.problem && <p className="warning-text small">{p.problem}</p>}
              </div>
              <div className="actions">
                <label className="check">
                  <input type="checkbox" checked={p.on} disabled={busy} onChange={(e) => void act(() => pluginApi.switch(p.id, e.target.checked))} /> On
                </label>
                {p.previous && (
                  <button disabled={busy} onClick={() => void act(() => pluginApi.goBack(p.id))}>
                    Go back to {p.previous}
                  </button>
                )}
                <button disabled={busy} onClick={() => setRemoving(p)}>
                  Remove
                </button>
              </div>
            </div>
            {p.downloads.map((d) => (
              <DownloadRow key={d.id} plugin={p.id} download={d} onChanged={() => void load()} />
            ))}
          </div>
        );
      })}
      {offer && (
        <ConfirmDialog
          title={offer.problem ? `${offer.manifest.name} can't be installed` : offer.replaces ? `Update ${offer.manifest.name}?` : `Install ${offer.manifest.name}?`}
          message={
            <>
              <p>
                {offer.manifest.description} {offer.replaces ? `Version ${offer.replaces} becomes ${offer.manifest.version}; you can go back.` : `Version ${offer.manifest.version}.`}
              </p>
              {offer.problem ? <p className="warning-text">{offer.problem}</p> : <Permissions of={offer.manifest} />}
            </>
          }
          confirmLabel={offer.problem ? "OK" : offer.replaces ? "Update" : "Install"}
          onCancel={() => setOffer(null)}
          onConfirm={() => {
            const { path, problem } = offer;
            setOffer(null);
            if (!problem) void act(() => pluginApi.install(path));
          }}
        />
      )}
      {removing && (
        <ConfirmDialog
          title={`Remove ${removing.manifest?.name ?? removing.id}?`}
          message="Its files and downloads are deleted. Your projects stay as they are."
          confirmLabel="Remove"
          danger
          onCancel={() => setRemoving(null)}
          onConfirm={() => {
            const { id } = removing;
            setRemoving(null);
            void act(() => pluginApi.remove(id));
          }}
        />
      )}
    </Section>
  );
}
