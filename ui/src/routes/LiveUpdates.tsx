// Live updates: how players of a published game get new versions, news and
// switched events from a web address of the creator's own. Homebrew makes
// the folder; the creator uploads it.
import { useCallback, useEffect, useState } from "react";
import { Link, Navigate } from "react-router-dom";
import { api, errorMessage } from "../api/client";
import type { SetupSnapshot } from "../api/types";
import { Notice, PageHeader, Section, formatBytes, formatDate } from "../components/ui";
import { candidates } from "../live/model";
import { newId } from "../progression/goals";
import { today } from "../shop/dates";
import { useApp } from "../state/AppContext";
import { useUnsaved } from "../studio/unsaved";
import type { Checks, LiveScreen, LiveSettings, NewsItem, Switch, Switches } from "../updates/types";

type Host = "cloudflare" | "netlify" | "own";
const HOSTS: [Host, string][] = [
  ["cloudflare", "Cloudflare Pages"],
  ["netlify", "Netlify"],
  ["own", "My own web site"],
];
const FOLDER = <code>upload-this-folder</code>;

/** What to do on the host's site: the first time, and with every update. */
function HostSteps({ host }: { host: Host }) {
  if (host === "cloudflare")
    return (
      <>
        <p className="small muted">Free, and lists no limit on downloads. The best choice when many people play your game.</p>
        <h4>The first time</h4>
        <ol className="live-steps">
          <li>
            Make a free account at <code>https://dash.cloudflare.com</code> and sign in.
          </li>
          <li>
            Open <strong>Workers &amp; Pages</strong>, choose <strong>Create application</strong>, then <strong>Get started</strong> and{" "}
            <strong>Drag and drop your files</strong>.
          </li>
          <li>
            Type a name, such as my-game. Your address becomes <code>https://my-game.pages.dev</code>; Cloudflare shows the exact one.
          </li>
          <li>
            Drag {FOLDER} into the page and choose <strong>Deploy site</strong>.
          </li>
        </ol>
        <h4>With every update</h4>
        <p>
          Open the project there, choose <strong>Create a new deployment</strong>, pick <strong>Production</strong> (not Preview) and drag {FOLDER} in.
        </p>
      </>
    );
  if (host === "netlify")
    return (
      <>
        <p className="small muted">Free, with the fewest steps. The free plan covers about 10 GB of downloads a month: 100 players getting a 100 MB game.</p>
        <h4>The first time</h4>
        <ol className="live-steps">
          <li>
            Make a free account at <code>https://app.netlify.com</code> and sign in. Without an account the site is locked with a password, and players can't
            reach it.
          </li>
          <li>
            Open <code>https://app.netlify.com/drop</code> and drag {FOLDER} onto it.
          </li>
          <li>Copy the address it shows, which ends in netlify.app.</li>
        </ol>
        <h4>With every update</h4>
        <p>
          Open the same project there, go to <strong>Production deploys</strong> and drag {FOLDER} in. Do not use the Drop page again: that makes a second site
          with another address.
        </p>
      </>
    );
  return (
    <>
      <p className="small muted">Any site that serves plain files over https works.</p>
      <h4>The first time, and with every update</h4>
      <ol className="live-steps">
        <li>Make a folder for the game on your site.</li>
        <li>
          Upload the files inside {FOLDER} to it. Upload <code>homebrew-live.json</code> last, so players never see a version whose files are not there yet.
        </li>
        <li>
          Your address is that folder's, such as <code>https://example.com/my-game</code>.
        </li>
      </ol>
    </>
  );
}

function Guide({ disabled, starter, onStarter, onOpen }: { disabled: boolean; starter: boolean; onStarter: () => void; onOpen: () => void }) {
  const [host, setHost] = useState<Host>("cloudflare");
  return (
    <div className="stack" role="group" aria-label="Setup instructions">
      <p>
        Your updates need a small web site of yours. You set it up once, and each update afterwards is the same upload again. Plans of the free hosts can
        change, so look at them before you choose.
      </p>
      <div className="segmented" role="group" aria-label="Web host">
        {HOSTS.map(([id, name]) => (
          <button key={id} type="button" aria-pressed={host === id} onClick={() => setHost(id)}>
            {name}
          </button>
        ))}
      </div>
      <p>
        {starter ? "The folder is ready to drag." : "A host wants something to upload before it gives you an address. Homebrew can make a folder with one page for that."}
      </p>
      <div className="row wrap">
        {starter ? (
          <button type="button" onClick={onOpen}>
            Open the folder
          </button>
        ) : (
          <button type="button" disabled={disabled} onClick={onStarter}>
            Make a starter folder
          </button>
        )}
      </div>
      <HostSteps host={host} />
    </div>
  );
}

function NewsEditor({ news, disabled, onChange }: { news: NewsItem[]; disabled: boolean; onChange: (n: NewsItem[]) => void }) {
  const set = (id: string, patch: Partial<NewsItem>) => onChange(news.map((n) => (n.id === id ? { ...n, ...patch } : n)));
  return (
    <div className="stack">
      <p className="small muted">Each player sees a piece of news once, when the game opens. It needs no new version.</p>
      {news.map((n, i) => (
        <div key={n.id} className="live-news stack" role="group" aria-label={`News ${i + 1}`}>
          <label>
            Title
            <input value={n.title} maxLength={120} disabled={disabled} onChange={(e) => set(n.id, { title: e.target.value })} />
          </label>
          <label>
            Text
            <textarea rows={3} maxLength={2000} value={n.text ?? ""} disabled={disabled} onChange={(e) => set(n.id, { text: e.target.value })} />
          </label>
          <div className="row">
            <span className="small muted">{n.at ? formatDate(n.at) : "New"}</span>
            <button type="button" className="small danger" disabled={disabled} onClick={() => onChange(news.filter((x) => x.id !== n.id))}>
              Remove
            </button>
          </div>
        </div>
      ))}
      <div>
        <button type="button" disabled={disabled || news.length >= 20} onClick={() => onChange([...news, { id: newId(), at: "", title: "" }])}>
          Add news
        </button>
      </div>
    </div>
  );
}

/** One event or shop item: as published, off, or on for some days. */
function SwitchRow({ name, value, disabled, onChange }: { name: string; value: Switch | undefined; disabled: boolean; onChange: (s: Switch | undefined) => void }) {
  const on = value?.state === "on" ? value : null;
  return (
    <div className="live-switch">
      <span>{name}</span>
      <select
        aria-label={name}
        value={value?.state ?? ""}
        disabled={disabled}
        onChange={(e) => onChange(e.target.value === "off" ? { state: "off" } : e.target.value === "on" ? { state: "on", from: today() } : undefined)}
      >
        <option value="">As published</option>
        <option value="off">Switched off</option>
        <option value="on">Switched on</option>
      </select>
      {on && (
        <span className="row wrap dates">
          <label>
            First day
            <input type="date" value={on.from ?? ""} disabled={disabled} onChange={(e) => onChange({ ...on, from: e.target.value })} />
          </label>
          <label>
            Last day
            <input type="date" value={on.until ?? ""} min={on.from} disabled={disabled} onChange={(e) => onChange({ ...on, until: e.target.value })} />
          </label>
          <span className="small muted">{on.until ? "" : "No last day, so it stays on."}</span>
        </span>
      )}
    </div>
  );
}

function SwitchList({ snap, value, disabled, onChange }: { snap: SetupSnapshot; value: Switches; disabled: boolean; onChange: (s: Switches) => void }) {
  const events = snap.rules.live?.events ?? [];
  const [names, setNames] = useState<Map<string, string>>(new Map());
  useEffect(() => {
    void api.listCards({}).then((cs) => setNames(new Map(cs.map((c) => [c.id, c.name]))), () => undefined);
  }, []);
  const items = candidates(snap.rules, "items", { card: (id) => names.get(id), deck: () => undefined });
  if (!events.length && !items.length)
    return (
      <p className="muted">
        Your game has no events or shop items yet. Make them under <Link to="/events">Events</Link> and <Link to="/shop">Shop</Link>.
      </p>
    );
  const set = (kind: "events" | "items", id: string, s: Switch | undefined) => {
    const { [id]: _old, ...rest } = value[kind] ?? {};
    onChange({ ...value, [kind]: s ? { ...rest, [id]: s } : rest });
  };
  return (
    <div className="stack">
      <p className="small muted">
        Change these for players without a new version. Switching an event off ends it: its currency, quests and items end with it. Only things the
        player's version of the game already has can be switched.
      </p>
      {events.length > 0 && (
        <div role="group" aria-label="Events">
          <h4>Events</h4>
          {events.map((e) => (
            <SwitchRow key={e.id} name={e.name} value={value.events?.[e.id]} disabled={disabled} onChange={(s) => set("events", e.id, s)} />
          ))}
        </div>
      )}
      {items.length > 0 && (
        <div role="group" aria-label="Shop items">
          <h4>Shop items</h4>
          {items.map((i) => (
            <SwitchRow key={i.id} name={i.name} value={value.items?.[i.id]} disabled={disabled} onChange={(s) => set("items", i.id, s)} />
          ))}
        </div>
      )}
    </div>
  );
}

const CHECKS: [keyof Checks, string, string][] = [
  ["atStart", "Show “Connecting to server” when the game opens", "The game waits a few seconds for the answer and offers a new version before it starts. Without this, it looks in the background."],
  ["again", "Check again before online matches and when a shop opens", "Catches updates and switches that came while the game was open, and refuses online matches with a copy of the game that was changed or is damaged."],
  ["newestOnly", "Online matches need the newest version", "Players with an older version are asked to update first."],
];

export function LiveUpdates() {
  const { project } = useApp();
  const [data, setData] = useState<LiveScreen | null>(null);
  const [snap, setSnap] = useState<SetupSnapshot | null>(null);
  const [draft, setDraft] = useState<LiveSettings | null>(null);
  const [status, setStatus] = useState<{ kind: "success" | "error"; text: string } | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [guide, setGuide] = useState(false);

  const show = useCallback((s: LiveScreen) => {
    setData(s);
    setDraft(s.settings);
  }, []);
  useEffect(() => {
    if (!project) return;
    void Promise.all([api.liveScreen(), api.getSetup()]).then(
      ([s, setup]) => {
        show(s);
        setSnap(setup);
        setGuide(!s.settings.address);
      },
      (e) => setStatus({ kind: "error", text: errorMessage(e) }),
    );
  }, [project, show]);
  const dirty = !!data && !!draft && JSON.stringify(draft) !== JSON.stringify(data.settings);
  useUnsaved(dirty);

  if (!project) return <Navigate to="/projects" replace />;
  if (!data || !draft || !snap) return status ? <Notice kind="error">{status.text}</Notice> : <p className="muted">Loading…</p>;

  const readOnly = project.readOnly;
  const off = readOnly || !!busy;
  const change = (patch: Partial<LiveSettings>) => setDraft({ ...draft, ...patch });
  /** Runs one button; what it returns is said. */
  const run = async (name: string, f: () => Promise<string | void>) => {
    setBusy(name);
    setStatus(null);
    try {
      const text = await f();
      if (text) setStatus({ kind: "success", text });
    } catch (e) {
      setStatus({ kind: "error", text: errorMessage(e) });
    } finally {
      setBusy(null);
    }
  };
  const save = async () => {
    const s = await api.saveLiveSettings(draft);
    show(s);
    return s;
  };
  const make = () =>
    run("make", async () => {
      const s = dirty ? await save() : data;
      if (s.blocked) throw new Error(s.blocked);
      const m = await api.makeLiveFiles();
      show(await api.liveScreen());
      return `The update files for version ${m.version} are ready: ${m.files} files, ${formatBytes(m.size)}. Upload the folder, then test your address.`;
    });
  const test = () =>
    run("test", async () => {
      const t = await api.testLiveAddress();
      return `It works. Version ${t.version} (${formatBytes(t.size)}) downloaded from your address the way players get it.`;
    });
  const open = () => run("open", () => api.openLiveFolder());
  const made = !!data.settings.madeAt && !!data.folder;

  return (
    <>
      <PageHeader
        title="Live updates"
        subtitle="Send new versions, news and events to players who already have your game. Your files stay at a web address of your own, and the game looks there when it opens."
        actions={
          <button type="button" className="primary" disabled={off || !dirty} onClick={() => void run("save", async () => (await save(), "Saved."))}>
            Save
          </button>
        }
      />
      {status && (
        <Notice kind={status.kind} onDismiss={() => setStatus(null)}>
          {status.text}
        </Notice>
      )}

      <Section
        title="1. Your web address"
        actions={
          <button type="button" className="small" aria-expanded={guide} onClick={() => setGuide(!guide)}>
            {guide ? "Hide instructions" : "How do I set this up?"}
          </button>
        }
      >
        <div className="stack">
          {guide && (
            <Guide
              disabled={off}
              starter={!!data.folder}
              onStarter={() =>
                void run("starter", async () => {
                  // Only the folder is new; what was typed stays.
                  const s = await api.makeLiveStarter();
                  setData({ ...data, folder: s.folder });
                  await api.openLiveFolder();
                })
              }
              onOpen={() => void open()}
            />
          )}
          <label>
            Web address
            <input value={draft.address} placeholder="https://my-game.pages.dev" disabled={off} onChange={(e) => change({ address: e.target.value })} />
          </label>
          <label className="check">
            <input type="checkbox" checked={draft.enabled} disabled={off} onChange={(e) => change({ enabled: e.target.checked })} />
            New versions of my game look for updates at this address
          </label>
          <p className="small muted">
            The address becomes part of your game when you publish. Give players the first version that has it by hand; copies from before can't find updates.
            Each player is asked once before their game goes online, and can say no.
          </p>
        </div>
      </Section>

      <Section title="2. Send an update">
        <div className="stack" role="group" aria-label="Send an update">
          {data.settings.enabled && data.blocked ? (
            <Notice kind="warning">
              No update files can be made yet: {data.blocked}. <Link to="/publish">Go to Publish</Link>
            </Notice>
          ) : !data.settings.enabled ? (
            <p className="muted">Enter your address, turn live updates on and save. Then publish a version that carries the address.</p>
          ) : made && data.upToDate && !dirty ? (
            <p>
              The update files are current: version {data.version}, made on {formatDate(data.settings.madeAt!)}. Players get them once you upload the folder.
            </p>
          ) : (
            <p>{made ? "Something changed since you last made the update files. Make them again and upload the folder." : `Version ${data.version} is ready to send.`}</p>
          )}
          <div className="row wrap">
            <button type="button" className="primary" disabled={off || (!dirty && !!data.blocked)} onClick={() => void make()}>
              {busy === "make" ? "Making…" : "Make the update files"}
            </button>
            <button type="button" disabled={!!busy || !made} onClick={() => void open()}>
              Open the folder
            </button>
            <button type="button" disabled={!!busy || !made || dirty} onClick={() => void test()}>
              {busy === "test" ? "Testing…" : "Test my address"}
            </button>
          </div>
          <p className="small muted">
            Upload everything in {FOLDER} each time. To take back a bad version, publish the older content again with a higher version number.
          </p>
        </div>
      </Section>

      <Section title="3. News">
        <NewsEditor news={draft.news} disabled={off} onChange={(news) => change({ news })} />
      </Section>

      <Section title="4. Switch events and shop items">
        <SwitchList snap={snap} value={draft.switches} disabled={off} onChange={(switches) => change({ switches })} />
      </Section>

      <Section title="5. When the game checks">
        <div className="stack">
          {CHECKS.map(([id, label, text]) => (
            <div key={id}>
              <label className="check">
                <input type="checkbox" checked={draft.checks[id]} disabled={off} onChange={(e) => change({ checks: { ...draft.checks, [id]: e.target.checked } })} />
                {label}
              </label>
              <p className="small muted">{text}</p>
            </div>
          ))}
          <p className="small muted">If your address does not answer, players can always go on playing. News, switches and these choices reach players with the next upload.</p>
          <p>
            The loading screen follows your game's theme. <Link to="/front-end?tab=loading">Design the loading screen</Link>
          </p>
        </div>
      </Section>
    </>
  );
}
