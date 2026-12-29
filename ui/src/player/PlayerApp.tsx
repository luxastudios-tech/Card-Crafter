// Homebrew Player: a game library, and for each game its decks and the
// table. A standalone export opens straight into its own game.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api, errorMessage } from "../api/client";
import { ErrorBoundary } from "../components/ErrorBoundary";
import { ConfirmDialog, Notice, PageHeader, Section, formatDate } from "../components/ui";
import { ReportButton } from "./ReportButton";
import { showsFrontEnd } from "../hub/model";
import type { SeatChoice } from "../opponents/model";
import { Avatar } from "../frontend/ScreenRenderer";
import { PlayerFace } from "../table/RealmsTable";
import { PlayTable } from "../routes/GameTable";
import { onlineApi, onMatch, useOnline } from "../online/model";
import { FindGame, OnlineLobby, OnlineScreen } from "../online/OnlinePlay";
import { OnlineMatch } from "../online/OnlineMatch";
import { playerHub } from "./hubDriver";
import { pickGameFile, playerApi, type InstallCheck, type InstalledGame, type OpenedGame, type PlayerInfo, type PreviewInfo } from "./api";
import { PlayerCollection } from "./PlayerCollection";
import { PlayerDecks } from "./PlayerDecks";
import { PlayerPacks } from "./PlayerPacks";
import { PlayerStatsScreen } from "./PlayerStats";
import { PlayerLimited } from "./PlayerLimited";
import { PlayerReplays } from "./PlayerReplays";
import { PlayerPuzzles, playerPuzzleHost } from "./PlayerPuzzles";
import { PlayerTutorials, TutorialOffer, playerTutorialHost } from "./PlayerTutorials";
import { hasPuzzles } from "../puzzles/model";
import { hasTutorials } from "../tutorials/model";
import { CreditsView, hasCredits } from "../frontend/CreditsView";
import { FrontEndShell } from "../frontend/FrontEndShell";
import type { Card, CardOwnership, PlayerProfile, SetupSnapshot, TermsView } from "../api/types";
import { WhatsNewDialog, WhatsNewPage, useWhatsNew } from "../progression/WhatsNew";
import type { ChangesView } from "../progression/types";
import { NewsToasts, newsMayHaveCome } from "../progression/NewsToasts";
import { frontFor, hasGoals, hasLooks, hasTournaments } from "../progression/goals";
import type { ProgressView } from "../progression/goalTypes";
import { PlayerRewards } from "./PlayerRewards";
import { PlayerRuns } from "./PlayerRuns";
import { GiftOffer, PlayerLive } from "./PlayerLive";
import { PreviewBar } from "./PreviewBar";
import { UndoneSales } from "./UndoneSales";
import { ExtraSettings } from "../frontend/extraSettings";
import { GameTerms, PlayerTermsGate, TermsButtons, termsToAsk, type GameToAgree } from "./Terms";
import { LiveGate, LivePanel, useLivePanel } from "./LiveUpdates";
import { PlayerCampaigns, PlayerShop } from "./PlayerCampaigns";
import { cardsCanBeLocked } from "../campaigns/model";
import type { Shop } from "../campaigns/types";
import { hubOf } from "../hub/model";
import { hasGifts, hasLive } from "../live/model";
import { setAhead } from "../shop/dates";
import { openShops } from "../shop/model";
import { PlayerTournaments } from "./PlayerTournaments";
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

function Library({ onOpen, onJoin }: { onOpen: (id: string) => void; onJoin: (id: string, code: string) => void }) {
  const [joining, setJoining] = useState(false);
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
          <>
            <button type="button" aria-expanded={joining} onClick={() => setJoining(!joining)}>
              Join a match…
            </button>
            <button type="button" className="primary" onClick={() => void openFile()}>
              Open a game file…
            </button>
          </>
        }
      />
      {error && (
        <Notice kind="error" onDismiss={() => setError(null)}>
          {error}
        </Notice>
      )}
      {joining && (
        <Section title="Join a match">
          <FindGame onFound={onJoin} onInstalled={() => void load()} />
        </Section>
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
                {g.liveAddress && <LivePanel game={g} onUpdated={load} />}
              </div>
            </li>
          ))}
        </ul>
      )}
      <TermsButtons />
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
  progress: ProgressView | null;
}

const takeNews = () => playerApi.takeNews();

/** The game's own front end (rules.frontEnd), with the Player's screens behind its buttons. */
function DesignedGame({ opened, data, onBack, standalone, mayAsk, openOther }: { openOther?: (id: string, code: string) => void; opened: OpenedGame; data: FrontData; onBack: () => void; standalone: boolean; mayAsk: boolean }) {
  const g = opened.game;
  // What the player earns shows in the profile and the settings.
  const [progress, setProgress] = useState(data.progress);
  const front = useMemo(() => frontFor(data.snap.rules, data.snap.rules.frontEnd!, progress), [data.snap, progress]);
  const cardMap = useMemo(() => new Map(data.cards.map((c) => [c.id, c])), [data.cards]);
  const news = useCallback(async () => {
    const got = await takeNews();
    if (got.length) void playerApi.progress().then(setProgress, () => undefined);
    return got;
  }, []);
  const [profile, setProfile] = useState(data.profile);
  const [ownership, setOwnership] = useState(data.ownership);
  const cardsMayHaveCome = () => {
    if (cardsCanBeLocked(data.snap.rules)) void playerApi.packStatus().then((s) => setOwnership(s.cards), () => undefined);
  };
  const afterMatch = async () => {
    const t = await rewardText();
    cardsMayHaveCome();
    return t;
  };
  const canBuild = g.deckMode === "builder";
  // The ready-drawn screens: one driver for as long as the game is open.
  const later = useRef({ afterMatch, name: profile.name });
  later.current = { afterMatch, name: profile.name };
  const hub = useMemo(() => {
    const after = () => later.current.afterMatch();
    return playerHub(data.snap, canBuild, (m, leave) => {
      const { name } = later.current;
      return (
        <PlayTable
          projectId={opened.summary.id}
          player
          header={<span />}
          afterMatch={after}
          preset={m ? { mode: m.mode, computer: m.computer as SeatChoice, decks: m.decks, rival: m.rival, rivalSecond: m.rivalSecond } : undefined}
          autoStart={!!m?.start}
          onEnded={leave}
          onLeave={leave}
          defaultName={name}
          puzzles={playerPuzzleHost(name, leave)}
          tutorials={playerTutorialHost(name, leave)}
        />
      );
    }, (deck) => <OnlineLobby gameId={g.id} deck={deck} name={later.current.name} onOtherGame={openOther} />);
  }, [data.snap, canBuild, opened.summary.id]);
  // The tutorial the game offered is on the table; closing it leads to the front end.
  const [learning, setLearning] = useState(false);
  if (learning) return <PlayTable projectId={opened.summary.id} player header={<span />} defaultName={profile.name} tutorials={playerTutorialHost(profile.name, () => setLearning(false))} />;
  return (
    <PlayerFace.Provider value={<Avatar profile={profile} host={{ cards: cardMap, snap: data.snap }} />}>
      {mayAsk && hasTutorials(data.snap) && <TutorialOffer gameName={g.name} playerName={profile.name} onPlay={() => setLearning(true)} />}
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
        hub={hub}
        onQuit={() => void playerApi.quit()}
        corner={
          !standalone && (
            <button type="button" className="small" onClick={onBack}>
              ← Library
            </button>
          )
        }
        renderBuiltIn={(page, action, back, run) => {
          if (page === "play")
            return (
              <PlayTable
                key={`${opened.summary.id}-${JSON.stringify(action)}`}
                projectId={opened.summary.id}
                player
                header={<span />}
                afterMatch={afterMatch}
                onLeave={back}
                preset={action.type === "play" ? { mode: action.mode, opponent: action.opponent } : undefined}
                defaultName={profile.name}
                puzzles={playerPuzzleHost(profile.name, back)}
                tutorials={playerTutorialHost(profile.name, back)}
              />
            );
          if (page === "whatsNew") return <WhatsNewPage load={playerApi.changes} />;
          if (page === "stats") return <PlayerStatsScreen />;
          if (page === "goals" || page === "looks") return <PlayerRewards page={page} gameKey={opened.summary.id} onChange={setProgress} />;
          if (page === "tournaments") return <TournamentSection gameId={opened.summary.id} playerName={profile.name} />;
          if (page === "campaign") return <PlayerCampaigns gameId={opened.summary.id} gameName={g.name} playerName={profile.name} only={action.type === "campaign" ? action.campaign : undefined} run={run} afterMatch={afterMatch} onChange={cardsMayHaveCome} />;
          if (page === "run") return <PlayerRuns gameId={opened.summary.id} gameName={g.name} playerName={profile.name} only={action.type === "run" ? action.run : undefined} run={run} afterMatch={afterMatch} onChange={cardsMayHaveCome} />;
          if (page === "events" || page === "gifts" || page === "tracks" || page === "unlocks") return <PlayerLive gameName={g.name} key={page} page={page} run={run} onChange={cardsMayHaveCome} />;
          if (page === "shop") return <PlayerShop shopId={action.type === "shop" ? action.shop : ""} gameName={g.name} run={run} onBack={back} onChange={cardsMayHaveCome} />;
          if (page === "puzzles") return <DesignedPuzzles gameId={opened.summary.id} playerName={profile.name} />;
          if (page === "tutorial") return <DesignedTutorials gameId={opened.summary.id} playerName={profile.name} />;
          if (page === "replays") return <PlayerReplays gameId={opened.summary.id} />;
          if (page === "limited") return <DesignedLimited gameId={opened.summary.id} playerName={profile.name} />;
          if (page === "packs")
            return (
              <PlayerPacks
                only={action.type === "packs" ? action.packs : undefined}
                onChange={(s) => setOwnership(s.cards)}
              />
            );
          return <PlayerDecks canBuild={g.deckMode === "builder"} gameId={opened.summary.id} />;
        }}
      />
      {/* The ready-drawn Home shows the gift itself. */}
      {mayAsk && !hubOf(data.snap.rules.frontEnd).enabled && hasGifts(data.snap.rules) && <GiftOffer gameName={g.name} snap={data.snap} cards={cardMap} onChange={cardsMayHaveCome} />}
      {mayAsk && <UndoneSales snap={data.snap} cards={cardMap} onChange={() => (cardsMayHaveCome(), newsMayHaveCome())} />}
      {(data.snap.rules.progression || data.snap.rules.campaigns || data.snap.rules.live) && <NewsToasts snap={data.snap} cards={cardMap} take={news} />}
    </PlayerFace.Provider>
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
        <PlayTable projectId={gameId} player header={<span />} afterMatch={rewardText} defaultName={playerName} onLeave={() => setPlaying(false)} staged />
      </div>
    );
  return <PlayerLimited playerName={playerName} onPlay={() => setPlaying(true)} />;
}

/** Tournaments, with the table in place: after a game the bracket is one click away. */
function TournamentSection({ gameId, playerName }: { gameId: string; playerName?: string }) {
  const [playing, setPlaying] = useState(false);
  if (playing)
    return (
      <div className="stack">
        <div className="way-back">
          <button type="button" className="small" onClick={() => setPlaying(false)}>
            ← Tournament
          </button>
        </div>
        <PlayTable projectId={gameId} player header={<span />} afterMatch={rewardText} defaultName={playerName} onLeave={() => setPlaying(false)} staged />
      </div>
    );
  return <PlayerTournaments playerName={playerName} onPlay={() => setPlaying(true)} />;
}

/** The shops of a game without a front end, one at a time. */
function Shops({ shops, gameName }: { shops: Shop[]; gameName: string }) {
  const [at, setAt] = useState(shops[0].id);
  return (
    <div className="stack">
      {shops.length > 1 && (
        <div className="segmented" role="group" aria-label="Shops">
          {shops.map((s) => (
            <button key={s.id} type="button" aria-pressed={s.id === at} onClick={() => setAt(s.id)}>
              {s.name}
            </button>
          ))}
        </div>
      )}
      <PlayerShop key={at} shopId={at} gameName={gameName} />
    </div>
  );
}

/** What the update just installed brought, once. */
function AfterUpdate({ gameName, onClose }: { gameName: string; onClose: () => void }) {
  const { data } = useWhatsNew(playerApi.changes);
  if (!data) return null;
  return <WhatsNewDialog gameName={gameName} v={data.view.versions[0]} snap={data.snap} cards={data.cards} onClose={onClose} />;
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

function GameScreen({ opened, onBack, standalone, openOther }: { openOther: (id: string, code: string) => void; opened: OpenedGame; onBack: () => void; standalone: boolean }) {
  const [tab, setTab] = useState<"play" | "online" | "decks" | "collection" | "packs" | "limited" | "puzzles" | "tutorial" | "replays" | "stats" | "goals" | "looks" | "tournaments" | "campaigns" | "runs" | "shop" | "events" | "whatsNew" | "credits" | "updates" | "terms">("play");
  const updates = useLivePanel();
  // What the updates of this game brought; shown by itself once after each.
  const [changes, setChanges] = useState<ChangesView | null>(null);
  const [checked, setChecked] = useState(false);
  /** The game, when it has currencies, looks, achievements or quests. */
  const [rewards, setRewards] = useState<{ snap: SetupSnapshot; cards: Map<string, Card> } | null>(null);
  // Games with card packs get a Packs section; games with sealed or draft events a Sealed & draft section.
  const [packs, setPacks] = useState(false);
  const [limited, setLimited] = useState(false);
  // Binders get a section of their own where no Packs section shows them.
  const [binders, setBinders] = useState(false);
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
    playerApi
      .changes()
      .then(setChanges, () => setChanges(null))
      .finally(() => setChecked(true));
  }, [opened.summary.id]);
  useEffect(() => {
    void (async () => {
      try {
        const s = await api.getSetup();
        setPacks(!!s.rules.packs?.enabled);
        setBinders(!s.rules.packs?.enabled && !!s.rules.frontEnd?.collection?.binder);
        setLimited(!!(s.rules.packs?.limited?.sealed?.enabled || s.rules.packs?.limited?.draft?.enabled));
        setPuzzles(hasPuzzles(s));
        setTutorials(hasTutorials(s));
        setReplays(!!s.rules.table?.replays);
        const f = s.rules.frontEnd;
        if (showsFrontEnd(f)) {
          const [cards, profile, progress, status] = await Promise.all([api.listCards({}), playerApi.profile().catch(() => ({ name: "" })), s.rules.progression || s.rules.live ? playerApi.progress().catch(() => null) : Promise.resolve(null), cardsCanBeLocked(s.rules) ? playerApi.packStatus() : Promise.resolve(null)]);
          setFront({ snap: s, cards, profile, ownership: status ? status.cards : null, progress });
        } else {
          setFront(null);
          if (s.rules.progression || s.rules.campaigns || s.rules.live) setRewards({ snap: s, cards: new Map((await api.listCards({})).map((c) => [c.id, c])) });
          void loadCredits(s).then(setCredits, () => setCredits(null));
        }
      } catch {
        setPacks(false);
        setFront(null);
      }
    })();
  }, [opened.summary.id]);
  if (front === undefined) return <p className="muted">Loading…</p>;
  const g = opened.game;
  const news = changes?.unseen && changes.versions[0] && (
    <AfterUpdate
      gameName={g.name}
      onClose={() => {
        setChanges({ ...changes, unseen: false });
        void playerApi.changesSeen().catch(() => undefined);
      }}
    />
  );
  // One question at a time: the tutorial is offered once the news is read.
  const mayAsk = checked && !news;
  if (front)
    return (
      <>
        <DesignedGame opened={opened} data={front} onBack={onBack} standalone={standalone} mayAsk={mayAsk} openOther={standalone ? undefined : openOther} />
        {news}
      </>
    );
  // Without a front end no button leads to the shops: they get a section.
  const shops = openShops(rewards?.snap.rules.campaigns);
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
        <button type="button" aria-pressed={tab === "online"} onClick={() => setTab("online")}>
          Play online
        </button>
        <button type="button" aria-pressed={tab === "decks"} onClick={() => setTab("decks")}>
          Decks
        </button>
        {binders && (
          <button type="button" aria-pressed={tab === "collection"} onClick={() => setTab("collection")}>
            Collection
          </button>
        )}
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
        {rewards && hasGoals(rewards.snap.rules) && (
          <button type="button" aria-pressed={tab === "goals"} onClick={() => setTab("goals")}>
            Achievements
          </button>
        )}
        {rewards && hasLooks(rewards.snap.rules) && (
          <button type="button" aria-pressed={tab === "looks"} onClick={() => setTab("looks")}>
            Looks
          </button>
        )}
        {rewards && hasTournaments(rewards.snap.rules) && (
          <button type="button" aria-pressed={tab === "tournaments"} onClick={() => setTab("tournaments")}>
            Tournaments
          </button>
        )}
        {(rewards?.snap.rules.campaigns?.list?.length ?? 0) > 0 && (
          <button type="button" aria-pressed={tab === "campaigns"} onClick={() => setTab("campaigns")}>
            Campaigns
          </button>
        )}
        {(rewards?.snap.rules.campaigns?.runs?.length ?? 0) > 0 && (
          <button type="button" aria-pressed={tab === "runs"} onClick={() => setTab("runs")}>
            Runs
          </button>
        )}
        {shops.length > 0 && (
          <button type="button" aria-pressed={tab === "shop"} onClick={() => setTab("shop")}>
            Shop
          </button>
        )}
        {rewards && hasLive(rewards.snap.rules) && (
          <button type="button" aria-pressed={tab === "events"} onClick={() => setTab("events")}>
            Events
          </button>
        )}
        {(changes?.versions.length ?? 0) > 0 && (
          <button type="button" aria-pressed={tab === "whatsNew"} onClick={() => setTab("whatsNew")}>
            What&apos;s new
          </button>
        )}
        <button type="button" aria-pressed={tab === "stats"} onClick={() => setTab("stats")}>
          Statistics
        </button>
        {updates && (
          <button type="button" aria-pressed={tab === "updates"} onClick={() => setTab("updates")}>
            Updates
          </button>
        )}
        <button type="button" aria-pressed={tab === "terms"} onClick={() => setTab("terms")}>
          Terms
        </button>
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
      {tutorials && mayAsk && <TutorialOffer gameName={g.name} onPlay={toTable} />}
      {tab === "play" ? (
        <PlayTable key={`${opened.summary.id}-${tableKey}`} projectId={opened.summary.id} player header={header} afterMatch={rewardText} puzzles={playerPuzzleHost("", () => setTab("puzzles"))} tutorials={playerTutorialHost("", () => setTab("tutorial"))} />
      ) : (
        <>
          {header}
          {tab === "online" ? (
            <OnlineScreen gameId={g.id} onOtherGame={standalone ? undefined : openOther} />
          ) : tab === "collection" ? (
            <PlayerCollection />
          ) : tab === "packs" ? (
            <PlayerPacks />
          ) : tab === "stats" ? (
            <PlayerStatsScreen />
          ) : tab === "goals" || tab === "looks" ? (
            <PlayerRewards key={tab} page={tab} gameKey={opened.summary.id} />
          ) : tab === "tournaments" ? (
            <TournamentSection gameId={opened.summary.id} />
          ) : tab === "campaigns" ? (
            <PlayerCampaigns gameId={opened.summary.id} gameName={g.name} afterMatch={rewardText} />
          ) : tab === "runs" ? (
            <PlayerRuns gameId={opened.summary.id} gameName={g.name} afterMatch={rewardText} />
          ) : tab === "shop" ? (
            <Shops shops={shops} gameName={g.name} />
          ) : tab === "events" ? (
            <PlayerLive
              run={(a) => {
                if (a.type === "shop") setTab("shop");
                if (a.type === "campaign") setTab("campaigns");
              }}
            />
          ) : tab === "whatsNew" ? (
            <WhatsNewPage load={playerApi.changes} />
          ) : tab === "updates" ? (
            updates
          ) : tab === "terms" ? (
            <TermsButtons game={g} />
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
      {news}
      {rewards && mayAsk && <UndoneSales snap={rewards.snap} cards={rewards.cards} />}
      {rewards && mayAsk && hasGifts(rewards.snap.rules) && <GiftOffer gameName={g.name} snap={rewards.snap} cards={rewards.cards} />}
      {rewards && <NewsToasts snap={rewards.snap} cards={rewards.cards} take={takeNews} />}
    </div>
  );
}

/** Homebrew Player's own terms come before everything, also in a standalone game. */
export function PlayerApp() {
  return (
    <PlayerTermsGate>
      <Games />
    </PlayerTermsGate>
  );
}

function Games() {
  const [info, setInfo] = useState<PlayerInfo | null>(null);
  const [opened, setOpened] = useState<OpenedGame | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [ready, setReady] = useState(false);
  const [preview, setPreview] = useState<PreviewInfo | null>(null);
  /** Another day or another player: every screen starts anew. */
  const [round, setRound] = useState(0);
  /** A game whose creator's terms the player has to agree to first. */
  const [asking, setAsking] = useState<{ game: GameToAgree; view: TermsView } | null>(null);
  /** Opens the game, or asks for its terms. */
  const enter = useCallback(async (id: string) => {
    const view = await termsToAsk(id);
    if (view) {
      const game = (await playerApi.games()).find((g) => g.id === id);
      setAsking({ game: game ?? { id, name: view.title, publisher: "the creator of the game" }, view });
      return;
    }
    setOpened(await playerApi.open(id));
    setAsking(null);
  }, []);

  useEffect(() => {
    void (async () => {
      try {
        const i = await playerApi.info();
        const trial = i.preview ?? null;
        if (trial) setAhead(trial.ahead);
        setInfo(i);
        // A standalone export: install (or update) its own game, then open it.
        if (i.bundledGame) {
          const c = await playerApi.checkFile(i.bundledGame);
          if (c.action.action === "install" || c.action.action === "update") await playerApi.install(i.bundledGame);
          // Refused because this copy is older than the installed game: play the newer one.
          const mine = c.action.action !== "refused" || (await playerApi.games()).some((g) => g.id === c.manifest.id && g.publisherKey === c.manifest.publisher.publicKey);
          if (mine) {
            if (trial) {
              const game = await playerApi.open(c.manifest.id);
              if (trial.persona === "rich") await playerApi.previewSet({ persona: "rich" });
              setPreview(trial);
              setOpened(game);
            } else await enter(c.manifest.id);
          }
          else if (c.action.action === "refused") setError(c.action.reason);
        } else {
          setOpened(await playerApi.current());
        }
      } catch (e) {
        setError(errorMessage(e));
      } finally {
        setReady(true);
      }
    })();
  }, [enter]);

  const again = useCallback(() => setRound((n) => n + 1), []);
  const online = useOnline();
  // A lobby that was found from the library or another game, joined from a page of its own.
  const [invited, setInvited] = useState<string | null>(null);
  const join = async (id: string, code: string) => {
    if (opened) await back();
    setInvited(code);
    await open(id);
  };
  const open = async (id: string) => {
    setError(null);
    try {
      await enter(id);
    } catch (e) {
      setError(errorMessage(e));
    }
  };
  const back = async () => {
    setInvited(null);
    setAsking(null);
    await playerApi.close().catch(() => {});
    setOpened(null);
  };

  if (asking) {
    const standalone = !!info?.bundledGame;
    return <GameTerms key={asking.view.textSha256} game={asking.game} view={asking.view} standalone={standalone} onDone={() => enter(asking.game.id)} onDecline={() => void (standalone ? playerApi.quit() : back())} />;
  }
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
        {ready &&
          (!opened ? (
            <Library onOpen={(id) => void open(id)} onJoin={(id, code) => void join(id, code)} />
          ) : (
            <ExtraSettings.Provider value={<TermsButtons game={opened.game} />}>
            <LiveGate key={`${opened.game.id}-${opened.game.version}`} game={opened.game} onUpdated={() => open(opened.game.id)} onChanged={again}>
              {online && onMatch(online) ? (
                <OnlineMatch
                  key={`online-${online.number}`}
                  projectId={opened.summary.id}
                  online={online}
                  onLeave={() => {
                    setInvited(null);
                    void onlineApi.leave();
                  }}
                />
              ) : invited ? (
                <div className="stack">
                  <div>
                    <button
                      type="button"
                      className="small"
                      onClick={() => {
                        setInvited(null);
                        void onlineApi.leave();
                      }}
                    >
                      ← {opened.game.name}
                    </button>
                  </div>
                  <OnlineScreen gameId={opened.game.id} code={invited} onOtherGame={(id, code) => void join(id, code)} />
                </div>
              ) : (
                <GameScreen key={round} opened={opened} onBack={() => void back()} standalone={!!info?.bundledGame} openOther={(id, code) => void join(id, code)} />
              )}
            </LiveGate>
            </ExtraSettings.Provider>
          ))}
        {preview && opened && (
          <PreviewBar
            info={preview}
            onChange={(next) => {
              setPreview(next);
              setRound((n) => n + 1);
            }}
          />
        )}
      </ErrorBoundary>
    </main>
  );
}
