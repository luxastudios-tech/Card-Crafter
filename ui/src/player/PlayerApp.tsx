// Homebrew Player: a game library, and for each game its decks and the
// table. A standalone export opens straight into its own game.
import { useCallback, useEffect, useState } from "react";
import { api, errorMessage } from "../api/client";
import { ErrorBoundary } from "../components/ErrorBoundary";
import { ConfirmDialog, Notice, PageHeader, Section, formatDate } from "../components/ui";
import { ReportButton } from "./ReportButton";
import { PlayTable } from "../routes/GameTable";
import { pickGameFile, playerApi, type InstallCheck, type InstalledGame, type OpenedGame, type PlayerInfo } from "./api";
import { PlayerDecks } from "./PlayerDecks";
import { PlayerPacks } from "./PlayerPacks";
import { PlayerLimited } from "./PlayerLimited";
import { PlayerReplays } from "./PlayerReplays";
import { PlayerPuzzles, playerPuzzleHost } from "./PlayerPuzzles";
import { PlayerTutorials, TutorialOffer, playerTutorialHost } from "./PlayerTutorials";
import { hasPuzzles } from "../puzzles/model";
import { hasTutorials } from "../tutorials/model";
import { CreditsView, hasCredits } from "../frontend/CreditsView";
import { FrontEndShell } from "../frontend/FrontEndShell";
import type { Card, CardOwnership, PlayerProfile, SetupSnapshot } from "../api/types";
import { amount, pointsName } from "../packs/ShopSettings";

/** What a finished match earned, in words (games that earn pack points or have a shop). */
async function rewardText(): Promise<string | null> {
  const r = await playerApi.matchReward();
  if (!r) return null;
  const s = await api.getSetup().catch(() => null);
  const packs = s?.rules.packs;
  const earning = !!packs?.earning?.enabled;
  const plain = earning && !packs?.earning?.name?.trim() && (packs?.packs ?? []).every((p) => p.pointCost === undefined || p.pointCost === 1);
  const pts = (n: number) => (plain ? `${n} pack${n === 1 ? "" : "s"}` : amount(n, pointsName(packs?.earning), packs?.earning?.icon));
  const cur = packs?.shop?.currency;
  const coins = (n: number) => (cur ? amount(n, cur.name, cur.icon) : String(n));
  const got = [r.packs > 0 && pts(r.packs), (r.currency ?? 0) > 0 && coins(r.currency!)].filter(Boolean).join(" and ");
  const have = [earning && (plain ? `${r.packsToOpen} pack${r.packsToOpen === 1 ? "" : "s"} to open` : pts(r.packsToOpen)), r.currencyTotal != null && coins(r.currencyTotal)].filter(Boolean).join(" and ");
  const left = have ? ` You have ${have}.` : "";
  if (got) return `${r.won ? "Win" : "Good game"}: you earned ${got}.${left}`;
  return `${r.note ?? "This match earned nothing."}${left}`;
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
        subtitle="Games made with Homebrew. Open a .cfgame file to add a game or update one."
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

/** What a game with a designed front end needs before its first screen shows. */
interface FrontData {
  snap: SetupSnapshot;
  cards: Card[];
  profile: PlayerProfile;
  ownership: CardOwnership[] | null;
}

/** The game's own front end (rules.frontEnd), with the Player's screens behind its buttons. */
function DesignedGame({ opened, data, onBack, standalone }: { opened: OpenedGame; data: FrontData; onBack: () => void; standalone: boolean }) {
  const g = opened.game;
  const front = data.snap.rules.frontEnd!;
  const [profile, setProfile] = useState(data.profile);
  const [ownership, setOwnership] = useState(data.ownership);
  // The tutorial the game offered is on the table; closing it leads to the front end.
  const [learning, setLearning] = useState(false);
  if (learning) return <PlayTable projectId={opened.summary.id} player header={<span />} defaultName={profile.name} tutorials={playerTutorialHost(profile.name, () => setLearning(false))} />;
  return (
    <>
      {hasTutorials(data.snap) && <TutorialOffer gameName={g.name} playerName={profile.name} onPlay={() => setLearning(true)} />}
      <FrontEndShell
        front={front}
        snap={data.snap}
        cards={data.cards}
        gameName={g.name}
        gameKey={opened.summary.id}
        profile={profile}
        saveProfile={async (p) => {
          const saved = await playerApi.saveProfile(p);
          setProfile(saved);
          return saved;
        }}
        ownership={ownership}
        onQuit={() => void playerApi.quit()}
        corner={
          !standalone && (
            <button type="button" className="small" onClick={onBack}>
              ← Library
            </button>
          )
        }
        renderBuiltIn={(page, action, back) => {
          if (page === "play")
            return (
              <PlayTable
                key={`${opened.summary.id}-${JSON.stringify(action)}`}
                projectId={opened.summary.id}
                player
                header={<span />}
                afterMatch={async () => {
                  const t = await rewardText();
                  if (data.snap.rules.packs?.enabled) void playerApi.packStatus().then((s) => setOwnership(s.cards)).catch(() => undefined);
                  return t;
                }}
                preset={action.type === "play" ? { mode: action.mode, opponent: action.opponent } : undefined}
                defaultName={profile.name}
                puzzles={playerPuzzleHost(profile.name, back)}
                tutorials={playerTutorialHost(profile.name, back)}
              />
            );
          if (page === "puzzles") return <DesignedPuzzles gameId={opened.summary.id} playerName={profile.name} />;
          if (page === "tutorial") return <DesignedTutorials gameId={opened.summary.id} playerName={profile.name} />;
          if (page === "replays") return <PlayerReplays gameId={opened.summary.id} />;
          if (page === "limited") return <DesignedLimited gameId={opened.summary.id} playerName={profile.name} />;
          if (page === "packs")
            return (
              <PlayerPacks
                onChange={(s) => setOwnership(s.cards)}
              />
            );
          return <PlayerDecks canBuild={g.deckMode === "builder"} gameId={opened.summary.id} />;
        }}
      />
    </>
  );
}

/** Sealed & draft inside a designed front end: a match against a rival opens the table in place. */
function DesignedLimited({ gameId, playerName }: { gameId: string; playerName: string }) {
  const [playing, setPlaying] = useState(false);
  if (playing)
    return (
      <div className="stack">
        <div>
          <button type="button" className="small" onClick={() => setPlaying(false)}>
            ← Sealed &amp; draft
          </button>
        </div>
        <PlayTable projectId={gameId} player header={<span />} afterMatch={rewardText} defaultName={playerName} />
      </div>
    );
  return <PlayerLimited playerName={playerName} onPlay={() => setPlaying(true)} />;
}

/** Puzzles inside a designed front end: playing one opens the table in place. */
function DesignedPuzzles({ gameId, playerName }: { gameId: string; playerName: string }) {
  const [playing, setPlaying] = useState(false);
  if (!playing) return <PlayerPuzzles playerName={playerName} onPlay={() => setPlaying(true)} />;
  return <PlayTable projectId={gameId} player header={<span />} defaultName={playerName} puzzles={playerPuzzleHost(playerName, () => setPlaying(false))} />;
}

/** Tutorials inside a designed front end: playing one opens the table in place. */
function DesignedTutorials({ gameId, playerName }: { gameId: string; playerName: string }) {
  const [playing, setPlaying] = useState(false);
  if (!playing) return <PlayerTutorials playerName={playerName} onPlay={() => setPlaying(true)} />;
  return <PlayTable projectId={gameId} player header={<span />} defaultName={playerName} tutorials={playerTutorialHost(playerName, () => setPlaying(false))} />;
}

/** What the Credits section shows, or null for a game that credits no one. */
async function loadCredits(snap: SetupSnapshot) {
  if (!hasCredits(await api.listAssets())) return null;
  return { snap, cards: new Map((await api.listCards({})).map((c) => [c.id, c])) };
}

function GameScreen({ opened, onBack, standalone }: { opened: OpenedGame; onBack: () => void; standalone: boolean }) {
  const [tab, setTab] = useState<"play" | "decks" | "packs" | "limited" | "puzzles" | "tutorial" | "replays" | "credits">("play");
  // Games with card packs get a Packs section; games with sealed or draft events a Sealed & draft section.
  const [packs, setPacks] = useState(false);
  const [limited, setLimited] = useState(false);
  const [puzzles, setPuzzles] = useState(false);
  const [tutorials, setTutorials] = useState(false);
  const [replays, setReplays] = useState(false);
  // A game that credits its artists gets a Credits section.
  const [credits, setCredits] = useState<{ snap: SetupSnapshot; cards: Map<string, Card> } | null>(null);
  // Remounts the table after a sealed or draft match started elsewhere.
  const [tableKey, setTableKey] = useState(0);
  // A game with a designed front end shows it instead of these plain screens.
  const [front, setFront] = useState<FrontData | null | undefined>(undefined);
  useEffect(() => {
    void (async () => {
      try {
        const s = await api.getSetup();
        setPacks(!!s.rules.packs?.enabled);
        setLimited(!!(s.rules.packs?.limited?.sealed?.enabled || s.rules.packs?.limited?.draft?.enabled));
        setPuzzles(hasPuzzles(s));
        setTutorials(hasTutorials(s));
        setReplays(!!s.rules.table?.replays);
        const f = s.rules.frontEnd;
        if (f?.enabled && (f.screens?.length ?? 0) > 0) {
          const [cards, profile, status] = await Promise.all([api.listCards({}), playerApi.profile().catch(() => ({ name: "" })), s.rules.packs?.enabled ? playerApi.packStatus() : Promise.resolve(null)]);
          setFront({ snap: s, cards, profile, ownership: status ? status.cards : null });
        } else {
          setFront(null);
          void loadCredits(s).then(setCredits, () => setCredits(null));
        }
      } catch {
        setPacks(false);
        setFront(null);
      }
    })();
  }, [opened.summary.id]);
  if (front === undefined) return <p className="muted">Loading…</p>;
  if (front) return <DesignedGame opened={opened} data={front} onBack={onBack} standalone={standalone} />;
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
        {limited && (
          <button type="button" aria-pressed={tab === "limited"} onClick={() => setTab("limited")}>
            Sealed &amp; draft
          </button>
        )}
        {tutorials && (
          <button type="button" aria-pressed={tab === "tutorial"} onClick={() => setTab("tutorial")}>
            Tutorial
          </button>
        )}
        {puzzles && (
          <button type="button" aria-pressed={tab === "puzzles"} onClick={() => setTab("puzzles")}>
            Puzzles
          </button>
        )}
        {replays && (
          <button type="button" aria-pressed={tab === "replays"} onClick={() => setTab("replays")}>
            Replays
          </button>
        )}
        {credits && (
          <button type="button" aria-pressed={tab === "credits"} onClick={() => setTab("credits")}>
            Credits
          </button>
        )}
      </div>
    </div>
  );
  // Show the match that was just started elsewhere.
  const toTable = () => {
    setTableKey((k) => k + 1);
    setTab("play");
  };
  return (
    <div className="stack">
      {tutorials && <TutorialOffer gameName={g.name} onPlay={toTable} />}
      {tab === "play" ? (
        <PlayTable key={`${opened.summary.id}-${tableKey}`} projectId={opened.summary.id} player header={header} afterMatch={rewardText} puzzles={playerPuzzleHost("", () => setTab("puzzles"))} tutorials={playerTutorialHost("", () => setTab("tutorial"))} />
      ) : (
        <>
          {header}
          {tab === "packs" ? (
            <PlayerPacks />
          ) : tab === "credits" && credits ? (
            <CreditsView snap={credits.snap} cards={credits.cards} />
          ) : tab === "replays" ? (
            <PlayerReplays gameId={opened.summary.id} />
          ) : tab === "tutorial" ? (
            <PlayerTutorials onPlay={toTable} />
          ) : tab === "puzzles" ? (
            <PlayerPuzzles onPlay={toTable} />
          ) : tab === "limited" ? (
            <PlayerLimited onPlay={toTable} />
          ) : (
            <PlayerDecks canBuild={g.deckMode === "builder"} gameId={opened.summary.id} />
          )}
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
        {opened?.game.tester && <ReportButton key={opened.game.id} game={opened.game} />}
        {ready && (opened ? <GameScreen opened={opened} onBack={() => void back()} standalone={!!info?.bundledGame} /> : <Library onOpen={(id) => void open(id)} />)}
      </ErrorBoundary>
    </main>
  );
}
