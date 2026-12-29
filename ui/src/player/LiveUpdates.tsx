// Live updates in Homebrew Player: the question whether a game may look
// online, "Connecting to server" when it opens, the update itself, and news.
import { createContext, useCallback, useContext, useEffect, useRef, useState, type ReactNode } from "react";
import { errorMessage } from "../api/client";
import { Notice, formatBytes, formatDate } from "../components/ui";
import { LoadingScreen, useLoadingLook } from "../frontend/LoadingScreen";
import { ExtraSettings } from "../frontend/extraSettings";
import type { LiveView } from "../updates/types";
import { playerApi, type InstalledGame } from "./api";

type Game = Pick<InstalledGame, "id" | "name" | "version" | "liveAddress">;

const CHANGED = "homebrew-live-changed";
/** The creator switched something the open game shows. */
export const liveChanged = () => window.dispatchEvent(new Event(CHANGED));

/** Download and install the new version, with how far it is. */
function UpdateOffer({ game, update, later, laterLabel = "Not now", onUpdated }: { game: Game; update: NonNullable<LiveView["update"]>; later?: () => void; laterLabel?: string; onUpdated: () => void | Promise<void> }) {
  const [got, setGot] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const go = async () => {
    setError(null);
    setGot(0);
    try {
      await playerApi.liveUpdate(game.id, setGot);
      await onUpdated();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setGot(null);
    }
  };
  return (
    <div className="stack" role="group" aria-label="Update">
      <p>
        Version {update.version} is out. You have {game.version}.
      </p>
      {update.notes && <p className="live-notes">{update.notes}</p>}
      {update.needsNewerPlayer ? (
        <Notice kind="warning">This version needs a newer Homebrew Player. Download it from where you got this one, then update.</Notice>
      ) : (
        update.unfinishedMatch && <Notice kind="warning">You have an unfinished match. It can't go on after the update, so finish it first if you want to.</Notice>
      )}
      {error && <Notice kind="error">The update was not installed: {error}</Notice>}
      {got !== null ? (
        <>
          <progress aria-label="Download" max={update.size} value={got} />
          <p className="small muted">{got < update.size ? `Downloading: ${formatBytes(got)} of ${formatBytes(update.size)}` : "Installing…"}</p>
        </>
      ) : (
        <div className="row wrap">
          {!update.needsNewerPlayer && (
            <button type="button" className="primary" onClick={() => void go()}>
              Update now ({formatBytes(update.size)})
            </button>
          )}
          {later && (
            <button type="button" onClick={later}>
              {laterLabel}
            </button>
          )}
        </div>
      )}
      <p className="small muted">Your decks, cards and progress are kept.</p>
    </div>
  );
}

/** Everything about one game's updates: in the library, and in the game's settings. */
export function LivePanel({ game, onUpdated, onView }: { game: Game; onUpdated: () => void | Promise<void>; /** Hears what changed here. */ onView?: (v: LiveView | null) => void }) {
  const [live, show] = useState<LiveView | null>(null);
  const setLive = (v: LiveView | null) => {
    show(v);
    onView?.(v);
  };
  const [said, setSaid] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    void playerApi.live(game.id).then(show, () => show(null));
  }, [game.id, game.version]);
  if (!live) return null;
  const run = async (f: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    setSaid(null);
    try {
      await f();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  const look = async () => {
    const v = await playerApi.liveCheck(game.id, true);
    setLive(v);
    if (v && !v.update) setSaid("You have the newest version.");
  };
  const allow = (on: boolean) =>
    run(async () => {
      setLive(await playerApi.liveAllow(game.id, on));
      if (on) await look();
    });
  return (
    <div className="stack live-panel" role="group" aria-label={`Updates of ${game.name}`}>
      <label className="check">
        <input type="checkbox" checked={!!live.allowed} disabled={busy} onChange={(e) => void allow(e.target.checked)} />
        Look for updates and news at {live.host}
      </label>
      {error && <Notice kind="error">{error}</Notice>}
      {live.allowed && live.update && <UpdateOffer game={game} update={live.update} onUpdated={onUpdated} />}
      {live.allowed && (
        <div className="row wrap">
          <button type="button" disabled={busy} onClick={() => void run(look)}>
            {busy ? "Looking…" : "Check now"}
          </button>
          <span className="small muted">{said ?? (live.checkedAt ? `Last looked on ${formatDate(live.checkedAt)}.` : "")}</span>
        </div>
      )}
      {live.allowed && live.news.length > 0 && (
        <details>
          <summary>News ({live.news.length})</summary>
          <News news={live.news} />
        </details>
      )}
    </div>
  );
}

function News({ news }: { news: LiveView["news"] }) {
  return (
    <div className="stack">
      {[...news].reverse().map((n) => (
        <div key={n.id}>
          <strong>{n.title}</strong> <span className="small muted">{formatDate(n.at)}</span>
          {n.text && <p className="live-notes">{n.text}</p>}
        </div>
      ))}
    </div>
  );
}

const Open = createContext<ReactNode>(null);
/** The open game's updates, or nothing when it has none. */
export const useLivePanel = () => useContext(Open);

/** So long at least the game says that it connects: a flash would look broken. */
const SHOWN = 900;
const gameCover = (id: string) => playerApi.cover(id);

type Stage = "loading" | "ask" | "connecting" | "update" | "open";

/**
 * Stands before an open game. It asks once whether the game may look
 * online, connects when the creator wants that, and offers the update. No
 * answer from the address never keeps anyone from playing.
 */
export function LiveGate({ game, onUpdated, onChanged, shown = SHOWN, children }: { game: Game; onUpdated: () => void | Promise<void>; /** The creator switched events or shops: show the game anew. */ onChanged: () => void; /** Milliseconds. */ shown?: number; children: ReactNode }) {
  const [stage, setStage] = useState<Stage>(game.liveAddress ? "loading" : "open");
  const [live, setLive] = useState<LiveView | null>(null);
  const [offline, setOffline] = useState(false);
  /** The creator switched something while the game was already on the screen. */
  const [stale, setStale] = useState(false);
  const scenery = useLoadingLook(!!game.liveAddress, game.id, gameCover);
  const others = useContext(ExtraSettings);
  /** The player went on without waiting. */
  const passed = useRef(false);

  const look = useCallback(
    async (wait: boolean) => {
      setStage(wait ? "connecting" : "open");
      let v: LiveView | null = null;
      const least = wait && shown > 0 ? new Promise((r) => setTimeout(r, shown)) : null;
      try {
        v = await playerApi.liveCheck(game.id, false);
      } catch {
        if (wait && !passed.current) setOffline(true);
        // What was heard before still counts.
        v = await playerApi.live(game.id).catch(() => null);
      }
      await least;
      setLive(v);
      if (wait && !passed.current) setStage(v?.update ? "update" : "open");
      else if (v?.switched) setStale(true);
    },
    [game.id, shown],
  );
  useEffect(() => {
    if (!game.liveAddress) return;
    void playerApi.live(game.id).then(
      (v) => {
        setLive(v);
        if (!v || v.allowed === false) setStage("open");
        else if (v.allowed === null) setStage("ask");
        else void look(v.checks.atStart);
      },
      () => setStage("open"),
    );
  }, [game.id, game.liveAddress, look]);
  useEffect(() => {
    window.addEventListener(CHANGED, onChanged);
    return () => window.removeEventListener(CHANGED, onChanged);
  }, [onChanged]);

  if (!game.liveAddress) return <>{children}</>;
  if (stage !== "open" && (stage === "loading" || !scenery)) return <div className="loading-wait" role="status" aria-label="Loading" />;
  if (stage === "ask") {
    const answer = (on: boolean) =>
      void playerApi.liveAllow(game.id, on).then(
        () => (on ? look(true) : setStage("open")),
        () => setStage("open"),
      );
    return (
      <LoadingScreen look={scenery!} gameName={game.name}>
        <section className="loading-panel stack" aria-label="Online updates">
          <h1>Get updates for {game.name}?</h1>
          <p>
            The game can look for new versions and news from its creator at <strong>{live?.host}</strong>. It sends nothing about you or how you play. Like any
            web site, that site can see your internet address.
          </p>
          <div className="row wrap">
            <button type="button" className="primary" onClick={() => answer(true)}>
              Yes, look for updates
            </button>
            <button type="button" onClick={() => answer(false)}>
              No, stay offline
            </button>
          </div>
          <p className="small muted">You can change this later in the game's settings or in your library.</p>
        </section>
      </LoadingScreen>
    );
  }
  if (stage === "connecting")
    return (
      <LoadingScreen look={scenery!} gameName={game.name} connecting>
        <button
          type="button"
          className="loading-skip"
          onClick={() => {
            passed.current = true;
            setStage("open");
          }}
        >
          Play without connecting
        </button>
      </LoadingScreen>
    );
  if (stage === "update" && live?.update)
    return (
      <LoadingScreen look={scenery!} gameName={game.name}>
        <section className="loading-panel stack" aria-label="New version">
          <h1>{game.name} has an update</h1>
          <UpdateOffer game={game} update={live.update} later={() => setStage("open")} laterLabel="Play this version" onUpdated={onUpdated} />
        </section>
      </LoadingScreen>
    );
  const unread = live?.allowed ? live.news.filter((n) => n.unread) : [];
  const read = () => {
    void playerApi.liveNewsRead(game.id).catch(() => undefined);
    setLive((v) => v && { ...v, news: v.news.map((n) => ({ ...n, unread: false })) });
  };
  const heard = (v: LiveView | null) => {
    setLive(v);
    if (v?.switched) setStale(true);
    if (!v?.allowed) setOffline(false);
  };
  const panel = <LivePanel game={game} onUpdated={onUpdated} onView={heard} />;
  const settings = (
    <>
      {others}
      {panel}
    </>
  );
  return (
    <Open.Provider value={panel}>
      <ExtraSettings.Provider value={settings}>
        {children}
        {(offline || stale || unread.length > 0) && (
          <div className="live-corner">
            {stale && (
              <Notice onDismiss={() => setStale(false)}>
                <div className="stack">
                  Events or things for sale have changed.
                  <div>
                    <button
                      type="button"
                      onClick={() => {
                        setStale(false);
                        onChanged();
                      }}
                    >
                      Show the changes
                    </button>
                  </div>
                </div>
              </Notice>
            )}
            {offline && (
              <Notice kind="warning" onDismiss={() => setOffline(false)}>
                The game's server did not answer. You can play as usual, and the game asks again next time.
              </Notice>
            )}
            {unread.length > 0 && (
              <section className="panel stack live-note" aria-label="News">
                <h3>News from {live?.host}</h3>
                <News news={unread} />
                <div>
                  <button type="button" onClick={read}>
                    Close
                  </button>
                </div>
              </section>
            )}
          </div>
        )}
      </ExtraSettings.Provider>
    </Open.Provider>
  );
}
