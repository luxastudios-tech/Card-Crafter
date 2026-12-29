// Publish: sign a read-only snapshot of the game as a `.cfgame` file.
// The core checks everything (rules, decks, effects, assets, template
// versions) and writes nothing until the signed file reads back cleanly.
import { useCallback, useEffect, useRef, useState } from "react";
import { Link, Navigate } from "react-router-dom";
import { api, errorMessage } from "../api/client";
import { dialogs } from "../api/dialogs";
import type { Asset, Card, Deck, PublishCheck, PublishDefaults, PublishRequest, PublishResult, PublisherKeyInfo, SetupSnapshot, StandaloneInfo, StandaloneResult } from "../api/types";
import { ImageSelect, useAssetsRefresh } from "../components/ImageSelect";
import { Notice, PageHeader, Section, formatDate } from "../components/ui";
import { CardChangesView, hasCardChanges } from "../progression/WhatsNew";
import type { CardChanges } from "../progression/types";
import { useApp } from "../state/AppContext";

function slug(s: string) {
  return (
    s
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-+|-+$/g, "") || "game"
  );
}

function KeyPanel({ keyInfo, onChange, readOnly }: { keyInfo: PublisherKeyInfo | null; onChange: (k: PublisherKeyInfo) => void; readOnly: boolean }) {
  const [name, setName] = useState(keyInfo?.name ?? "");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => setName(keyInfo?.name ?? ""), [keyInfo?.name]);

  async function run(f: () => Promise<PublisherKeyInfo | null>) {
    setError(null);
    setBusy(true);
    try {
      const k = await f();
      if (k) onChange(k);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }
  const backup = () =>
    run(async () => {
      const dest = await dialogs.saveKeyBackup(`${slug(keyInfo?.name ?? "publisher")}-key.cfkey`);
      return dest ? api.backupPublisherKey(dest) : null;
    });
  const restore = () =>
    run(async () => {
      const file = await dialogs.pickKeyBackup();
      return file ? api.restorePublisherKey(file) : null;
    });

  if (!keyInfo) {
    return (
      <div className="stack" aria-label="Publisher key">
        <p>
          Every game you publish is signed with your personal publisher key. Players can then tell that a game is yours and has not been changed, and
          only you can publish updates to it. The key is kept in Homebrew's own data folder, not in the project.
        </p>
        <div className="row">
          <label>
            Publisher name
            <input value={name} maxLength={100} placeholder="Your name or studio" onChange={(e) => setName(e.target.value)} />
          </label>
          <button className="primary" disabled={busy || readOnly || !name.trim()} onClick={() => void run(() => api.createPublisherKey(name))}>
            Make my publisher key
          </button>
          <button disabled={busy} onClick={() => void restore()}>
            Restore from a backup…
          </button>
        </div>
        {error && <Notice kind="error">{error}</Notice>}
      </div>
    );
  }
  return (
    <div className="stack" aria-label="Publisher key">
      <div className="row">
        <label>
          Publisher name
          <input value={name} maxLength={100} onChange={(e) => setName(e.target.value)} />
        </label>
        <button disabled={busy || !name.trim() || name.trim() === keyInfo.name} onClick={() => void run(() => api.renamePublisher(name))}>
          Save name
        </button>
      </div>
      <p className="small muted">
        Key <code>{keyInfo.fingerprint}</code>, made {formatDate(keyInfo.createdAt)}.
        {keyInfo.backedUpAt && ` Backed up ${formatDate(keyInfo.backedUpAt)}.`}
      </p>
      <p className="small muted">
        Public key, safe to share: <code>{keyInfo.publicKey}</code>
      </p>
      {!keyInfo.backedUpAt && (
        <Notice kind="warning">
          Back up your publisher key. If this computer is lost or reset without a backup, you can never publish updates to your games under the same
          identity again.
        </Notice>
      )}
      <div className="row">
        <button disabled={busy} onClick={() => void backup()}>
          Back up key…
        </button>
      </div>
      {error && <Notice kind="error">{error}</Notice>}
    </div>
  );
}

const PLATFORM: Record<string, string> = { windows: "Windows", linux: "Linux", macos: "macOS" };

function megabytes(n: number) {
  return `${(n / 1024 / 1024).toFixed(1)} MB`;
}

/** Pack a published game with Homebrew Player into a zip that runs on its own. */
function StandalonePanel({ latest }: { latest: string | null }) {
  const [info, setInfo] = useState<StandaloneInfo | null>(null);
  const [done, setDone] = useState<StandaloneResult | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    api.standaloneInfo().then(setInfo, (e) => setError(errorMessage(e)));
  }, []);

  async function pack(gameFile: string | null) {
    setError(null);
    setDone(null);
    const file = gameFile ?? (await dialogs.pickGame());
    if (!file) return;
    try {
      const dest = await dialogs.saveStandalone(await api.standaloneZipName(file));
      if (!dest) return;
      setBusy(true);
      setDone(await api.exportStandalone(file, dest));
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }

  if (!info) return error ? <Notice kind="error">{error}</Notice> : <p className="muted">Loading…</p>;
  if (!info.available) {
    return <p className="muted">Homebrew Player did not come with this copy of Homebrew, so standalone games can't be packed here. Reinstall Homebrew to get it.</p>;
  }
  const platform = PLATFORM[info.platform ?? ""] ?? info.platform;
  return (
    <div className="stack" aria-label="Standalone game">
      <p>
        Pack a published game with Homebrew Player into one zip for {platform}. Players unpack it and run the program inside: it opens straight into your
        game, with no Homebrew, installer or internet connection needed. Their decks are kept when they unpack a newer version.
      </p>
      {error && (
        <Notice kind="error" onDismiss={() => setError(null)}>
          {error}
        </Notice>
      )}
      {done && (
        <Notice kind="success">
          <p>
            Saved <code>{done.path}</code> ({megabytes(done.size)}). Players unpack it and run <strong>{done.program}</strong>.
          </p>
        </Notice>
      )}
      <div className="row">
        {latest && (
          <button className="primary" disabled={busy} onClick={() => void pack(latest)}>
            {busy ? "Packing…" : "Pack the version just published…"}
          </button>
        )}
        <button disabled={busy} onClick={() => void pack(null)}>
          Pack a published game…
        </button>
      </div>
      {platform === "Windows" && (
        <p className="small muted">Windows 10 and 11 have everything it needs. Older Windows may ask for Microsoft's WebView2 runtime.</p>
      )}
    </div>
  );
}

/** The page players see after updating to this version. */
function WhatsNewPanel({ req, first, onChange }: { req: PublishRequest; first: boolean; onChange: (p: Partial<PublishRequest>) => void }) {
  const [data, setData] = useState<{ changes: CardChanges; snap: SetupSnapshot; cards: Map<string, Card> } | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    if (first) return;
    void (async () => {
      try {
        const changes = await api.changesSincePublish();
        if (!changes) return;
        const [snap, cards] = await Promise.all([api.getSetup(), api.listCards({})]);
        setData({ changes, snap, cards: new Map(cards.map((c) => [c.id, c])) });
      } catch (e) {
        setError(errorMessage(e));
      }
    })();
  }, [first]);
  const c = data?.changes;
  if (first) return <p className="muted">From your second version on, players see here what changed when their game updates.</p>;
  return (
    <div className="stack">
      <p className="small muted">After an update, players see your notes and every new, changed and removed card.</p>
      <label>
        Notes about this version
        <textarea rows={3} maxLength={4000} value={req.notes ?? ""} placeholder="What did you add or change?" onChange={(e) => onChange({ notes: e.target.value })} />
      </label>
      <label className="check">
        <input type="checkbox" checked={!req.hideChanges} onChange={(e) => onChange({ hideChanges: !e.target.checked })} />
        Show players which cards are new or changed
      </label>
      {error && <Notice kind="error">{error}</Notice>}
      {data && c && !hasCardChanges(c) && <p className="small muted">No card has changed since you last published.</p>}
      {data && c && hasCardChanges(c) && (
        <details className="whats-new">
          <summary>Since you last published: {`${c.added?.length ?? 0} new, ${c.changed?.length ?? 0} changed, ${c.removed?.length ?? 0} removed`}</summary>
          <CardChangesView changes={c} snap={data.snap} cards={data.cards} />
        </details>
      )}
    </div>
  );
}

export function Publish() {
  const { project } = useApp();
  const [defaults, setDefaults] = useState<PublishDefaults | null>(null);
  const [keyInfo, setKeyInfo] = useState<PublisherKeyInfo | null>(null);
  const [req, setReq] = useState<PublishRequest | null>(null);
  const [decks, setDecks] = useState<Deck[]>([]);
  const [assets, setAssets] = useState<Asset[]>([]);
  const [check, setCheck] = useState<PublishCheck | null>(null);
  const [result, setResult] = useState<PublishResult | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const seq = useRef(0);
  useAssetsRefresh(setAssets);

  const load = useCallback(async () => {
    try {
      const [s, d, a] = await Promise.all([api.publishDefaults(), api.listDecks(), api.listAssets()]);
      setDefaults(s.defaults);
      setKeyInfo(s.key);
      setReq(s.defaults.request);
      setDecks(d);
      setAssets(a);
    } catch (e) {
      setError(errorMessage(e));
    }
  }, []);
  useEffect(() => {
    if (project) void load();
  }, [project, load]);

  const refreshCheck = useCallback(async (r: PublishRequest) => {
    const n = ++seq.current;
    try {
      const c = await api.checkPublish(r);
      if (n === seq.current) setCheck(c);
    } catch (e) {
      if (n === seq.current) setError(errorMessage(e));
    }
  }, []);
  useEffect(() => {
    if (!req) return;
    const t = setTimeout(() => void refreshCheck(req), 250);
    return () => clearTimeout(t);
  }, [req, keyInfo, refreshCheck]);

  if (!project) return <Navigate to="/projects" replace />;
  if (!req || !defaults) {
    return (
      <>
        <PageHeader title="Publish game" />
        {error ? <Notice kind="error">{error}</Notice> : <p className="muted">Loading…</p>}
      </>
    );
  }

  const update = (patch: Partial<PublishRequest>) => {
    setResult(null);
    setReq({ ...req, ...patch });
  };
  const toggleDeck = (id: string, on: boolean) => update({ decks: on ? [...req.decks, id] : req.decks.filter((d) => d !== id) });
  const images = assets.filter((a) => ["image/png", "image/jpeg", "image/webp"].includes(a.mime));
  const blocked = !check || check.errors.length > 0 || !keyInfo;

  async function doPublish(choose: boolean) {
    if (!req) return;
    setError(null);
    let dest: string | null = null;
    if (choose) {
      dest = await dialogs.saveGame(`${slug(req.name)}-${req.version}.cfgame`);
      if (!dest) return;
    }
    setBusy(true);
    try {
      const r = await api.publishGame(req, dest);
      setResult(r);
      const s = await api.publishDefaults();
      setDefaults(s.defaults);
      setReq(s.defaults.request);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <>
      <PageHeader
        title="Publish game"
        subtitle="Sign a finished, read-only copy of your game as a .cfgame file that players open in Homebrew Player. You keep editing this project and publish again for a new version."
      />
      {error && (
        <Notice kind="error" onDismiss={() => setError(null)}>
          {error}
        </Notice>
      )}
      {result && (
        <Notice kind="success">
          <p>
            Published {req.name} version {result.version} to <code>{result.path}</code>.
          </p>
          <p className="small">
            Package fingerprint <code>{result.packageHash.slice(7, 23)}</code>, signed by {result.publisher.name} (key {result.publisher.fingerprint}).
            Players open it in Homebrew Player, or pack it below as a standalone game.
          </p>
          <p className="small">
            Players who already have your game can get this version online: <Link to="/live-updates">Live updates</Link>.
          </p>
        </Notice>
      )}

      <Section title="Publisher">
        <KeyPanel keyInfo={keyInfo} onChange={setKeyInfo} readOnly={project.readOnly} />
      </Section>

      <Section title="Game">
        <div className="stack">
          <label>
            Name
            <input value={req.name} maxLength={120} onChange={(e) => update({ name: e.target.value })} />
          </label>
          <label>
            Version
            <input value={req.version} onChange={(e) => update({ version: e.target.value })} />
            <small className="muted">
              {defaults.previousVersion
                ? `Last published: ${defaults.previousVersion}${defaults.lastPublishedAt ? ` on ${formatDate(defaults.lastPublishedAt)}` : ""}. Players update only to a newer version.`
                : "First publish."}
            </small>
          </label>
          <label>
            Description
            <textarea rows={3} maxLength={2000} value={req.description} onChange={(e) => update({ description: e.target.value })} />
          </label>
          <label>
            Cover image
            <ImageSelect label="Cover image" kind="artwork" value={req.coverAssetId} images={images} emptyLabel="No cover" onChange={(id) => update({ coverAssetId: id })} />
          </label>
          <label className="check">
            <input type="checkbox" checked={!!req.tester} onChange={(e) => update({ tester: e.target.checked })} />
            This is a version for testers
          </label>
          {req.tester && (
            <small className="muted">
              Players get a Report button. It makes a file with their note and a replay of their match, which they send to you. Add those files under Tester
              reports to watch what happened.
            </small>
          )}
          {defaults.gameIdEditable ? (
            <label>
              Game id
              <input value={req.gameId} placeholder="yourname.game-name" onChange={(e) => update({ gameId: e.target.value.toLowerCase() })} />
              <small className="muted">
                Your name, a dot, then the game's name. It is fixed after the first publish so players' copies can update, and custom effects in the game
                must start with the same first part.
              </small>
            </label>
          ) : (
            <p className="small muted">
              Game id <code>{defaults.gameId}</code>. It stays the same for every version, so players' copies update.
            </p>
          )}
        </div>
      </Section>

      <Section title="Decks">
        <div className="stack">
          <label className="check">
            <input type="radio" name="deck-mode" checked={req.deckMode === "premade"} onChange={() => update({ deckMode: "premade" })} />
            Players use the premade decks below
          </label>
          <label className="check">
            <input type="radio" name="deck-mode" checked={req.deckMode === "builder"} onChange={() => update({ deckMode: "builder" })} />
            Premade decks, and players can build their own from every card in the game
          </label>
          {decks.length === 0 ? (
            <p className="muted">This project has no saved decks yet. Make them in the Deck Builder.</p>
          ) : (
            <fieldset>
              <legend>Premade decks</legend>
              {decks.map((d) => (
                <label key={d.id} className="check">
                  <input type="checkbox" checked={req.decks.includes(d.id)} onChange={(e) => toggleDeck(d.id, e.target.checked)} />
                  {d.name}
                </label>
              ))}
            </fieldset>
          )}
        </div>
      </Section>

      <Section title="What's new">
        <WhatsNewPanel key={defaults.lastPublishedAt ?? ""} req={req} first={!defaults.previousVersion} onChange={update} />
      </Section>

      <Section title="Terms for players">
        <p>
          Players accept your own terms before they play. <Link to="/player-terms">Write or change them under Player terms</Link>.
        </p>
      </Section>

      <Section title="Check">
        {!check ? (
          <p className="muted">Checking…</p>
        ) : (
          <div className="stack" aria-label="Publish check">
            <p>
              {check.cards} cards, {check.decks} premade decks, {check.assets} images and fonts, {check.effects} custom effects, and the game rules.
            </p>
            {check.errors.length > 0 && (
              <Notice kind="error">
                <ul>
                  {check.errors.map((e) => (
                    <li key={e}>{e}</li>
                  ))}
                </ul>
              </Notice>
            )}
            {check.warnings.length > 0 && (
              <Notice kind="warning">
                <ul>
                  {check.warnings.map((w) => (
                    <li key={w}>{w}</li>
                  ))}
                </ul>
              </Notice>
            )}
            <p className="small muted">
              The signature proves the game is yours and unchanged, and stops anyone else from publishing updates as you. It does not hide the files: someone
              determined can still open the package and look at the cards and art.
            </p>
            <div className="row">
              <button className="primary" disabled={blocked || busy || project.readOnly} onClick={() => void doPublish(false)}>
                {busy ? "Publishing…" : "Publish to the project's exports folder"}
              </button>
              <button disabled={blocked || busy || project.readOnly} onClick={() => void doPublish(true)}>
                Publish to…
              </button>
              {!keyInfo && <span className="small muted">Make your publisher key first.</span>}
            </div>
          </div>
        )}
      </Section>

      <Section title="Standalone game">
        <StandalonePanel latest={result?.path ?? null} />
      </Section>
    </>
  );
}
