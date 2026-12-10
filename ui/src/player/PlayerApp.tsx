// CardForge Player: a game library, and for each game its decks and the
// table. A standalone export opens straight into its own game.
import { useCallback, useEffect, useState } from "react";
import { api, errorMessage } from "../api/client";
import { ErrorBoundary } from "../components/ErrorBoundary";
import { ConfirmDialog, Notice, PageHeader, Section, formatDate } from "../components/ui";
import { PlayTable } from "../routes/GameTable";
import { pickGameFile, playerApi, type InstallCheck, type InstalledGame, type OpenedGame, type PlayerInfo } from "./api";
import { PlayerDecks } from "./PlayerDecks";
import { PlayerPacks } from "./PlayerPacks";

/** What a finished match earned, in words (games that earn packs). */
async function rewardText(): Promise<string | null> {
  const r = await playerApi.matchReward();
  if (!r) return null;
  const left = `You have ${r.packsToOpen} pack${r.packsToOpen === 1 ? "" : "s"} to open.`;
  if (r.packs > 0) return `${r.won ? "Win" : "Good game"}: you earned ${r.packs} pack${r.packs === 1 ? "" : "s"}. ${left}`;
  return `${r.note ?? "This match earned no packs."} ${left}`;
}

function Cover({ game }: { game: InstalledGame }) {
  const [src, setSrc] = useState<string | null>(null);
  useEffect(() => {
    if (!game.cover) return;
    void playerApi
      .cover(game.id)
      .then(setSrc)
      .catch(() => setSrc(null));
  }, [game.id, game.cover, game.installedAt]);
  return src ? <img className="player-cover" src={src} alt="" /> : <div className="player-cover player-cover-empty" aria-hidden />;
}

function InstallPrompt({ check, onInstall, onCancel, busy }: { check: InstallCheck; onInstall: () => void; onCancel: () => void; busy: boolean }) {
  const m = check.manifest;
  const a = check.action;
  return (
    <Section title={`${m.name} ${m.version}`}>
      <div className="stack" aria-label="Install game">
        <p>
          Published by <strong>{m.publisher.name}</strong> (key <code>{check.fingerprint}</code>) on {formatDate(m.publishedAt)}. The signature checks out: this
          is the game as its publisher made it.
        </p>
        {m.description && <p className="muted">{m.description}</p>}
        {a.action === "refused" && <Notice kind="error">{a.reason}</Notice>}
        {a.action === "alreadyInstalled" && <Notice>This exact version is already in your library.</Notice>}
        {a.action === "update" && <Notice>This updates the game from version {a.from}. Your own decks are kept.</Notice>}
        <div className="row">
          {(a.action === "install" || a.action === "update") && (
            <button type="button" className="primary" disabled={busy} onClick={onInstall}>
              {a.action === "update" ? "Update" : "Install"}
            </button>
          )}
          <button type="button" onClick={onCancel}>
            {a.action === "install" || a.action === "update" ? "Cancel" : "Close"}
          </button>
        </div>
      </div>
    </Section>
  );
}

function Library({ onOpen }: { onOpen: (id: string) => void }) {
  const [games, setGames] = useState<InstalledGame[] | null>(null);
  const [check, setCheck] = useState<{ path: string; check: InstallCheck } | null>(null);
  const [removing, setRemoving] = useState<InstalledGame | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const load = useCallback(async () => {
    try {
      setGames(await playerApi.games());
    } catch (e) {
      setError(errorMessage(e));
    }
  }, []);
  useEffect(() => {
    void load();
  }, [load]);

  async function openFile() {
    setError(null);
    const path = await pickGameFile();
    if (!path) return;
    try {
      setCheck({ path, check: await playerApi.checkFile(path) });
    } catch (e) {
      setError(errorMessage(e));
    }
  }
  async function install() {
    if (!check) return;
    setBusy(true);
    setError(null);
    try {
      await playerApi.install(check.path);
      setCheck(null);
      await load();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }
  async function remove(g: InstalledGame) {
    setRemoving(null);
    try {
      await playerApi.remove(g.id);
      await load();
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  return (
    <>
      <PageHeader
        title="Your games"
        subtitle="Games made with CardForge. Open a .cfgame file to add a game or update one."
        actions={
          <button type="button" className="primary" onClick={() => void openFile()}>
            Open a game file…
          </button>
        }
      />
      {error && (
        <Notice kind="error" onDismiss={() => setError(null)}>
          {error}
        </Notice>
      )}
      {check && <InstallPrompt check={check.check} busy={busy} onInstall={() => void install()} onCancel={() => setCheck(null)} />}
      {games === null ? (
        <p className="muted">Loading…</p>
      ) : games.length === 0 ? (
        <p className="muted">No games yet. Open a .cfgame file someone shared with you.</p>
      ) : (
        <ul className="player-library" aria-label="Games">
          {games.map((g) => (
            <li key={g.id} className="panel">
              <Cover game={g} />
              <div className="stack">
                <h3>{g.name}</h3>
                <p className="small muted">
                  Version {g.version} · by {g.publisher} (key <code>{g.fingerprint}</code>)
                </p>
                {g.description && <p className="small">{g.description}</p>}
                <div className="row">
                  <button type="button" className="primary" onClick={() => onOpen(g.id)}>
                    Play
                  </button>
                  <button type="button" className="danger" onClick={() => setRemoving(g)}>
                    Remove
                  </button>
                </div>
              </div>
            </li>
          ))}
        </ul>
      )}
      {removing && (
        <ConfirmDialog
          title="Remove game"
          message={`Remove ${removing.name} from your library? Your own decks for it are kept in case you add it again.`}
          confirmLabel="Remove"
          danger
          onCancel={() => setRemoving(null)}
          onConfirm={() => void remove(removing)}
        />
      )}
    </>
  );
}

function GameScreen({ opened, onBack, standalone }: { opened: OpenedGame; onBack: () => void; standalone: boolean }) {
  const [tab, setTab] = useState<"play" | "decks" | "packs">("play");
  // Games with card packs get a Packs section.
  const [packs, setPacks] = useState(false);
  useEffect(() => {
    void api
      .getSetup()
      .then((s) => setPacks(!!s.rules.packs?.enabled))
      .catch(() => setPacks(false));
  }, [opened.summary.id]);
  const g = opened.game;
  const header = (
    <div className="row wrap player-game-header">
      {!standalone && (
        <button type="button" onClick={onBack}>
          ← Library
        </button>
      )}
      <h1>{g.name}</h1>
      <span className="muted small">
        {g.version} · by {g.publisher}
      </span>
      <span className="spacer" />
      <div className="segmented" role="group" aria-label="Game sections">
        <button type="button" aria-pressed={tab === "play"} onClick={() => setTab("play")}>
          Play
        </button>
        <button type="button" aria-pressed={tab === "decks"} onClick={() => setTab("decks")}>
          Decks
        </button>
        {packs && (
          <button type="button" aria-pressed={tab === "packs"} onClick={() => setTab("packs")}>
            Open packs
          </button>
        )}
      </div>
    </div>
  );
  return (
    <div className="stack">
      {tab === "play" ? (
        <PlayTable key={opened.summary.id} projectId={opened.summary.id} player header={header} afterMatch={rewardText} />
      ) : (
        <>
          {header}
          {tab === "packs" ? <PlayerPacks /> : <PlayerDecks canBuild={g.deckMode === "builder"} />}
        </>
      )}
    </div>
  );
}

export function PlayerApp() {
  const [info, setInfo] = useState<PlayerInfo | null>(null);
  const [opened, setOpened] = useState<OpenedGame | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [ready, setReady] = useState(false);

  useEffect(() => {
    void (async () => {
      try {
        const i = await playerApi.info();
        setInfo(i);
        // A standalone export: install (or update) its own game, then open it.
        if (i.bundledGame) {
          const c = await playerApi.checkFile(i.bundledGame);
          if (c.action.action === "install" || c.action.action === "update") await playerApi.install(i.bundledGame);
          if (c.action.action !== "refused") setOpened(await playerApi.open(c.manifest.id));
          else setError(c.action.reason);
        } else {
          setOpened(await playerApi.current());
        }
      } catch (e) {
        setError(errorMessage(e));
      } finally {
        setReady(true);
      }
    })();
  }, []);

  const open = async (id: string) => {
    setError(null);
    try {
      setOpened(await playerApi.open(id));
    } catch (e) {
      setError(errorMessage(e));
    }
  };
  const back = async () => {
    await playerApi.close().catch(() => {});
    setOpened(null);
  };

  return (
    <main className="content player-content">
      <ErrorBoundary>
        {!ready && <p className="muted">Loading…</p>}
        {error && (
          <Notice kind="error" onDismiss={() => setError(null)}>
            {error}
          </Notice>
        )}
        {ready && (opened ? <GameScreen opened={opened} onBack={() => void back()} standalone={!!info?.bundledGame} /> : <Library onOpen={(id) => void open(id)} />)}
      </ErrorBoundary>
    </main>
  );
}
