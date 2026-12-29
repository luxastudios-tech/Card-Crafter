// Live updates: how players of a published game get new versions, news and
// switched events from a web address of the creator's own. Homebrew makes
// the folder; the creator uploads it.
import { useCallback, useEffect, useState } from "react";
import { Link, Navigate } from "react-router-dom";
import { api, errorMessage } from "../api/client";
import { dialogs } from "../api/dialogs";
import type { SetupSnapshot } from "../api/types";
import { Notice, PageHeader, Section, formatBytes, formatDate } from "../components/ui";
import { candidates, isBundle, type Member } from "../live/model";
import { newId } from "../progression/goals";
import { today } from "../shop/dates";
import { useApp } from "../state/AppContext";
import { useUnsaved } from "../studio/unsaved";
import type { Checks, LiveScreen, LiveSettings, NewsItem, Switch, Switches } from "../updates/types";

type Host = "git" | "cloudflare" | "netlify" | "own";
const HOSTS: [Host, string][] = [
  ["cloudflare", "Cloudflare Pages"],
  ["netlify", "Netlify"],
  ["git", "A git repository"],
  ["own", "My own web site"],
];
const FOLDER = <code>upload-this-folder</code>;

/** What to do on the host's site: the first time, and with every update. */
function HostSteps({ host }: { host: Host }) {
  if (host === "git")
    return (
      <>
        <p className="small muted">For a site that is updated by itself each time you push, such as Cloudflare Pages connected to GitHub.</p>
        <h4>The first time</h4>
        <ol className="live-steps">
          <li>
            Make a folder for the game in the repository, such as <code>updates</code>.
          </li>
          <li>
            Enter your site's address with that folder at the end, such as <code>https://example.com/updates</code>.
          </li>
          <li>
            Under <strong>Send an update</strong>, choose that folder on this computer. Homebrew then puts the update files there for you.
          </li>
        </ol>
        <h4>With every update</h4>
        <p>Make the update files, then commit and push. Your site has them a minute or so later.</p>
      </>
    );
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

function Guide({ first, disabled, starter, onStarter, onOpen }: { first: Host; disabled: boolean; starter: boolean; onStarter: () => void; onOpen: () => void }) {
  const [host, setHost] = useState<Host>(first);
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
      {host !== "git" && (
        <>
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
        </>
      )}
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

/** One event or thing for sale: as published, off, or on for some days. */
function SwitchRow({ name, value, offOnly, disabled, onChange }: { name: string; value: Switch | undefined; offOnly?: boolean; disabled: boolean; onChange: (s: Switch | undefined) => void }) {
  const on = value?.state === "on" ? value : null;
  return (
    <div className={`live-switch${value ? " changed" : ""}`}>
      <span>{name}</span>
      <select
        aria-label={name}
        value={value?.state ?? ""}
        disabled={disabled}
        onChange={(e) => onChange(e.target.value === "off" ? { state: "off" } : e.target.value === "on" ? { state: "on", from: today() } : undefined)}
      >
        <option value="">As published</option>
        <option value="off">Switched off</option>
        {!offOnly && <option value="on">Switched on</option>}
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

const KINDS: [keyof Switches, string][] = [
  ["events", "Events"],
  ["packs", "Card packs"],
  ["decks", "Decks for sale"],
  ["items", "Shop items"],
  ["looks", "Cosmetics"],
];
/** With more than this, there is a box to find one. */
const MANY = 10;

function SwitchList({ snap, value, disabled, onChange }: { snap: SetupSnapshot; value: Switches; disabled: boolean; onChange: (s: Switches) => void }) {
  const { rules } = snap;
  const [names, setNames] = useState<{ cards: Map<string, string>; decks: Map<string, string> }>({ cards: new Map(), decks: new Map() });
  const [find, setFind] = useState("");
  const sellsDecks = !!rules.packs?.shop?.enabled && !!rules.packs.shop.decks?.length;
  useEffect(() => {
    const byId = (list: { id: string; name: string }[]) => new Map(list.map((x) => [x.id, x.name]));
    void Promise.all([api.listCards({}), sellsDecks ? api.listDecks() : []]).then(([c, d]) => setNames({ cards: byId(c), decks: byId(d) }), () => undefined);
  }, [sellsDecks]);
  const called = { card: (id: string) => names.cards.get(id), deck: (id: string) => names.decks.get(id) };
  const selling = !!rules.packs?.enabled && !!rules.packs.shop?.enabled;
  // A look that a shop item sells goes with that item.
  const inShops = new Set((rules.campaigns?.shops ?? []).flatMap((s) => s.items ?? []).flatMap((i) => (i.sells.type === "look" && !isBundle(i) ? [i.sells.lookId] : [])));
  const lists: Record<keyof Switches, Member[]> = {
    events: rules.live?.events ?? [],
    packs: rules.packs?.enabled ? candidates(rules, "packs", called) : [],
    decks: selling ? candidates(rules, "decks", called) : [],
    items: candidates(rules, "items", called),
    looks: (rules.progression?.looks ?? []).filter((l) => l.price && !inShops.has(l.id)),
  };
  const all = Object.values(lists).flat().length;
  if (!all)
    return (
      <p className="muted">
        Your game has no events or things for sale yet. Make them under <Link to="/events">Events</Link> and <Link to="/shop">Shop</Link>.
      </p>
    );
  const set = (kind: keyof Switches, id: string, s: Switch | undefined) => {
    const { [id]: _old, ...rest } = value[kind] ?? {};
    onChange({ ...value, [kind]: s ? { ...rest, [id]: s } : rest });
  };
  const wanted = find.trim().toLowerCase();
  const shown = KINDS.map(([kind, title]) => ({ kind, title, list: lists[kind].filter((m) => m.name.toLowerCase().includes(wanted)) })).filter((g) => g.list.length);
  return (
    <div className="stack">
      <p className="small muted">
        Change these for players without a new version. Switching an event off ends it: its currency, quests and items end with it. Only things the
        player's version of the game already has can be switched.
      </p>
      {all > MANY && <input type="search" aria-label="Find something to switch" placeholder="Find by name" value={find} onChange={(e) => setFind(e.target.value)} />}
      {!shown.length && <p className="muted">Nothing here has that name.</p>}
      {shown.map(({ kind, title, list }) => (
        <div key={kind} role="group" aria-label={title}>
          <h4>{title}</h4>
          {list.map((m) => (
            <SwitchRow key={m.id} name={m.name} value={value[kind]?.[m.id]} offOnly={kind === "looks"} disabled={disabled} onChange={(s) => set(kind, m.id, s)} />
          ))}
        </div>
      ))}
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
      return `The update files for version ${m.version} are ready: ${m.files} files, ${formatBytes(m.size)}. ${s.siteFolder ? "They are in your site's folder. Commit and push it" : "Upload the folder"}, then test your address.`;
    });
  const test = () =>
    run("test", async () => {
      const t = await api.testLiveAddress();
      return `It works. Version ${t.version} (${formatBytes(t.size)}) downloaded from your address the way players get it.`;
    });
  const open = () => run("open", () => api.openLiveFolder());
  const made = !!data.settings.madeAt && !!data.folder;
  const site = data.siteFolder;
  const send = site ? "commit and push your site's folder" : "upload the folder";
  const live = data.settings.enabled;
  /** The main switch works at once. Whatever else was typed waits for Save. */
  const turn = (enabled: boolean) =>
    run("turn", async () => {
      const s = await api.saveLiveSettings({ ...data.settings, enabled, ...(enabled ? { address: draft.address } : {}) });
      setData(s);
      setDraft({ ...draft, enabled, address: enabled ? s.settings.address : draft.address });
      if (enabled) return "Live updates are on. Publish a new version, so your game knows the address.";
      return s.settings.madeAt && !s.upToDate
        ? `Live updates are off for new versions. To switch them off for players who already have your game, make the update files once more, then ${send}.`
        : "Live updates are off.";
    });
  const choose = async () => {
    const f = await dialogs.pickFolder("Choose the folder of your web site for the update files", site ?? undefined);
    if (f)
      await run("site", async () => {
        const s = await api.setLiveSite(f);
        setData(s);
        return `The update files go to ${s.siteFolder} from now on.`;
      });
  };

  return (
    <>
      <PageHeader
        title="Live updates"
        subtitle="Send new versions, news and events to players who already have your game. Your files stay at a web address of your own, and the game looks there when it opens."
      />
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
              first={site ? "git" : "cloudflare"}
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
            <input type="checkbox" checked={live} disabled={off || (!live && !draft.address.trim())} onChange={(e) => void turn(e.target.checked)} />
            Live updates are {live ? "on" : "off"}
          </label>
          <p className="small muted">
            {live
              ? "Switching this off takes effect for new versions right away, and for players who already have your game with one last upload. "
              : draft.address.trim()
                ? ""
                : "Enter your address to switch live updates on. "}
            The address becomes part of your game when you publish. Give players the first version that has it by hand; copies from before can't find updates.
            Each player is asked once before their game goes online, and can say no.
          </p>
        </div>
      </Section>

      <Section title="2. Send an update">
        <div className="stack" role="group" aria-label="Send an update">
          {live && data.blocked ? (
            <Notice kind="warning">
              No update files can be made yet: {data.blocked}. <Link to="/publish">Go to Publish</Link>
            </Notice>
          ) : !live && (data.blocked || !made) ? (
            <p className="muted">Enter your address and switch live updates on. Then publish a version that carries the address.</p>
          ) : !live ? (
            <p>
              {data.upToDate
                ? "Live updates are off, and the update files say so. Players' games stop showing news and switches once the files are online."
                : `Players who already have your game don't know yet that live updates are off. Make the update files once more, then ${send}.`}
            </p>
          ) : made && data.upToDate && !dirty ? (
            <p>
              The update files are current: version {data.version}, made on {formatDate(data.settings.madeAt!)}. Players get them once you {send}.
            </p>
          ) : (
            <p>{made ? `Something changed since you last made the update files. Make them again, then ${send}.` : `Version ${data.version} is ready to send.`}</p>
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
          {site ? (
            <div className="live-site">
              <span>
                The update files go into your site's folder: <code>{site}</code>
              </span>
              <span className="row wrap">
                <button type="button" className="small" disabled={off} onClick={() => void choose()}>
                  Change
                </button>
                <button
                  type="button"
                  className="small"
                  disabled={off}
                  onClick={() => void run("site", async () => (setData(await api.setLiveSite(null)), "Homebrew no longer puts files in that folder. The files there stay."))}
                >
                  Stop using it
                </button>
              </span>
            </div>
          ) : (
            <div className="live-site">
              <span>Is your site a folder or git repository on this computer? Homebrew can put the update files there for you.</span>
              <button type="button" className="small" disabled={off} onClick={() => void choose()}>
                Choose the folder
              </button>
            </div>
          )}
          <p className="small muted">
            {!site && <>Upload everything in {FOLDER} each time. </>}To take back a bad version, publish the older content again with a higher version number.
          </p>
        </div>
      </Section>

      <Section title="3. News">
        <NewsEditor news={draft.news} disabled={off} onChange={(news) => change({ news })} />
      </Section>

      <Section title="4. Switch events and things for sale">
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

      {(dirty || status) && (
        <div className="live-bar" role="region" aria-label="Save and send">
          {status && (
            <Notice kind={status.kind} onDismiss={() => setStatus(null)}>
              {status.text}
            </Notice>
          )}
          {dirty && (
            <div className="row wrap">
              <span className="live-bar-text">Not saved yet. {live ? `Players get your changes once you make the update files, then ${send}.` : ""}</span>
              <button type="button" disabled={off} onClick={() => setDraft(data.settings)}>
                Undo changes
              </button>
              <button
                type="button"
                className={live && !data.blocked ? undefined : "primary"}
                disabled={off}
                onClick={() => void run("save", async () => (await save()).settings.enabled && made ? "Saved. Players get this once you make the update files." : "Saved.")}
              >
                Save
              </button>
              {live && !data.blocked && (
                <button type="button" className="primary" disabled={off} onClick={() => void make()}>
                  Save and make the files
                </button>
              )}
            </div>
          )}
        </div>
      )}
    </>
  );
}
