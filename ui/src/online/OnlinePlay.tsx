// Before an online match: host one, or join one from this network or with an
// invite code. If the host plays a game or version this computer doesn't
// have, it can be fetched from the host and is installed like any other file:
// after the signature was checked and its publisher shown.
import { listen } from "@tauri-apps/api/event";
import { useEffect, useRef, useState } from "react";
import { api, errorMessage } from "../api/client";
import type { DeckReport, SetupSnapshot } from "../api/types";
import { Notice } from "../components/ui";
import { playerApi, type InstallCheck, type PlayerDeck } from "../player/api";
import { formatName } from "../setup/formats";
import { onlineApi, useOnline, type Found, type LobbyInfo, type OnlineState } from "./model";

const NAME = "online-name";
const readName = () => {
  try {
    return localStorage.getItem(NAME) ?? "";
  } catch {
    return "";
  }
};

const megabytes = (n: number) => `${Math.max(0.1, n / 1_000_000).toFixed(n < 10_000_000 ? 1 : 0)} MB`;
const played = (i: LobbyInfo) => `${i.game.name} ${i.game.version}`;

/** A lobby whose game is not the one here: say why, and offer to get it. */
function OtherGame({ found, code, onInstalled, onCancel }: { found: Found; code: string; onInstalled?: (id: string) => void; onCancel: () => void }) {
  const { info } = found;
  const [part, setPart] = useState<number | null>(null);
  const [got, setGot] = useState<InstallCheck | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    const off = listen<{ got: number; size: number }>("online-progress", (e) => setPart(e.payload.got / Math.max(1, e.payload.size))).catch(() => () => undefined);
    return () => void off.then((f) => f());
  }, []);
  const run = async (f: () => Promise<void>) => {
    setError(null);
    try {
      await f();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setPart(null);
    }
  };
  const fetchIt = () =>
    run(async () => {
      setPart(0);
      setGot((await onlineApi.fetch(code)).check);
    });
  const a = got?.action;
  return (
    <div className="online-card" role="group" aria-label="The host's game">
      <p>
        <strong>{info.host}</strong> plays <strong>{played(info)}</strong>. {found.have === "missing" ? "You don't have this game." : found.installed === info.game.version ? "Your copy says the same version but is another file." : `You have version ${found.installed}.`} Both players need the same one.
      </p>
      {got && a ? (
        <>
          <p>
            Published by <strong>{got.manifest.publisher.name}</strong> (key <code>{got.fingerprint}</code>). The signature checks out.
          </p>
          {a.action === "refused" && <Notice kind="error">{a.reason}</Notice>}
          <div className="online-row">
            {(a.action === "install" || a.action === "update") && (
              <button type="button" className="primary" onClick={() => void run(async () => onInstalled?.(await onlineApi.install()))}>
                {a.action === "update" ? `Update to ${got.manifest.version}` : "Install"}
              </button>
            )}
            <button type="button" onClick={onCancel}>
              Cancel
            </button>
          </div>
        </>
      ) : part !== null ? (
        <p role="status">Getting the game from {info.host}: {Math.round(part * 100)}%</p>
      ) : (
        <div className="online-row">
          {onInstalled && (
            <button type="button" className="primary" onClick={() => void fetchIt()}>
              Get it from {info.host} ({megabytes(info.fileSize)})
            </button>
          )}
          <button type="button" onClick={onCancel}>
            Cancel
          </button>
        </div>
      )}
      {error && <Notice kind="error">{error}</Notice>}
    </div>
  );
}

/** Pick a lobby from this network or type a code; `onFound` once this computer has its game. */
export function FindGame({ onFound, onInstalled, gameId, fixed }: { /** This Player plays one game only: no other can be fetched. */ fixed?: boolean; onFound: (id: string, code: string) => void | Promise<void>; onInstalled?: () => void; /** The open game, which needs no opening. */ gameId?: string }) {
  const online = useOnline();
  const [code, setCode] = useState("");
  const [other, setOther] = useState<{ found: Found; code: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    onlineApi.lookAround().catch((e) => setError(errorMessage(e)));
    return () => void onlineApi.stopLooking().catch(() => undefined);
  }, []);
  const go = async (c: string) => {
    setBusy(true);
    setError(null);
    setOther(null);
    try {
      const found = await onlineApi.find(c);
      if (found.have !== "same") setOther({ found, code: c });
      else await onFound(found.info.game.id, c);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  const lobbies = online?.lobbies ?? [];
  return (
    <div className="online-find">
      <ul className="online-lobbies" aria-label="Lobbies on your network">
        {lobbies.map((l) => (
          <li key={l.code}>
            <span>
              <b>{l.info.host}</b>
              <em>{l.info.game.id === gameId ? `Version ${l.info.game.version}` : played(l.info)}</em>
            </span>
            <button type="button" disabled={busy} onClick={() => void go(l.code)}>
              Join
            </button>
          </li>
        ))}
        {!lobbies.length && <li className="none">Looking for lobbies on your network…</li>}
      </ul>
      <form
        className="online-row"
        onSubmit={(e) => {
          e.preventDefault();
          if (code.trim() && !busy) void go(code);
        }}
      >
        <input aria-label="Invite code" placeholder="Or paste an invite code" value={code} onChange={(e) => setCode(e.target.value)} spellCheck={false} autoComplete="off" />
        <button type="submit" disabled={busy || !code.trim()}>
          Join
        </button>
      </form>
      {busy && <p role="status">Reaching the host…</p>}
      {error && <Notice kind="error">{error}</Notice>}
      {other && (
        <OtherGame
          key={other.code}
          found={other.found}
          code={other.code}
          onCancel={() => setOther(null)}
          onInstalled={
            fixed
              ? undefined
              : (id) => {
                  onInstalled?.();
                  setOther(null);
                  void onFound(id, other.code);
                }
          }
        />
      )}
    </div>
  );
}

/** A lobby this player sits in. */
function Lobby({ online, deck, deckProblem }: { online: OnlineState; deck: PlayerDeck | undefined; deckProblem: string | null }) {
  const t = online.table!;
  const [copied, setCopied] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const run = (f: () => Promise<unknown>) => void f().then(() => setError(null), (e) => setError(errorMessage(e)));
  const others = t.players.filter((p, i) => p && i !== t.seat);
  return (
    <div className="online-card" role="group" aria-label="Lobby">
      {online.code ? (
        <>
          <h3>Your lobby is open</h3>
          <p>
            Send this invite code to the other player.{online.onLan ? " On your own network they can also pick your lobby from the list." : ""}
          </p>
          <textarea readOnly aria-label="Your invite code" rows={3} value={online.code} onFocus={(e) => e.target.select()} />
          <div className="online-row">
            <button
              type="button"
              className="primary"
              onClick={() => {
                const failed = () => setError("The code could not be copied. Select it and copy it yourself.");
                if (navigator.clipboard) void navigator.clipboard.writeText(online.code!).then(() => setCopied(true), failed);
                else failed();
              }}
            >
              {copied ? "Copied" : "Copy the code"}
            </button>
          </div>
          <p role="status">{others.length ? `${others.join(", ")} is here and picks a deck.` : "Waiting for a player…"}</p>
        </>
      ) : (
        <>
          <h3>{t.players[0] ? `${t.players[0]}'s lobby` : "Joining…"}</h3>
          {t.reconnecting ? <p role="status">The connection is lost. Trying again…</p> : t.ready ? <p role="status">Your deck is in. The match starts in a moment.</p> : <p>Pick a deck to begin.</p>}
          {!t.ready && (
            <div className="online-row">
              <button type="button" className="primary" disabled={!deck || !!deckProblem || t.phase !== "lobby"} onClick={() => run(() => onlineApi.deck(deck!.id, deck!.secondaryId ?? null))}>
                Play with {deck?.name ?? "this deck"}
              </button>
            </div>
          )}
          {deckProblem && <p className="online-hint">{deckProblem}</p>}
        </>
      )}
      {error && <Notice kind="error">{error}</Notice>}
      <div className="online-row">
        <button type="button" onClick={() => run(onlineApi.leave)}>
          {online.code ? "Close the lobby" : "Leave the lobby"}
        </button>
      </div>
    </div>
  );
}

/** Hosting and joining with a deck picked beside it. */
export function OnlineLobby({ gameId, deck, name, code, onOtherGame }: { gameId: string; deck: PlayerDeck | undefined; /** The player's name in this game. */ name?: string; /** A lobby to join at once. */ code?: string; /** The lobby plays another game, which is here now. */ onOtherGame?: (id: string, code: string) => void }) {
  const online = useOnline();
  const [me, setMe] = useState(() => readName() || name || "");
  const [onLan, setOnLan] = useState(true);
  const [report, setReport] = useState<{ id: string; r: DeckReport } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    if (!deck) return;
    let live = true;
    void api.checkDeck(deck.id).then((r) => live && setReport({ id: deck.id, r }), () => undefined);
    return () => {
      live = false;
    };
  }, [deck]);
  const problem = !deck ? "Pick a deck first." : report?.id === deck.id && !report.r.valid ? `“${deck.name}” does not follow the deck rules yet.` : null;
  const run = async (f: () => Promise<unknown>) => {
    setBusy(true);
    setError(null);
    try {
      localStorage.setItem(NAME, me.trim());
    } catch {
      // Only remembered where there is room.
    }
    try {
      await f();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  const join = (c: string) =>
    run(async () => {
      await onlineApi.join(c, me.trim());
      // A deck for the host's format is brought at once; else the lobby asks for one.
      const t = (await onlineApi.state()).table;
      if (deck && !problem && t?.phase === "lobby" && (t.terms.format ?? "") === (deck.formatId ?? "")) await onlineApi.deck(deck.id, deck.secondaryId ?? null);
    });
  // An invite that led here is joined at once by a player with a name; the
  // deck can be chosen in the lobby.
  const [invited, setInvited] = useState(code);
  const enter = () =>
    run(async () => {
      await onlineApi.join(invited!, me.trim());
      setInvited(undefined);
    });
  const entered = useRef(false);
  useEffect(() => {
    if (!invited || !me.trim() || entered.current) return;
    entered.current = true;
    void enter();
  }, []);

  if (!online) return <p>Loading…</p>;
  const t = online.table;
  if (t && t.phase !== "closed") return <Lobby online={online} deck={deck} deckProblem={problem} />;
  return (
    <div className="online-play">
      {t?.closed && (
        <Notice kind="warning" onDismiss={() => void onlineApi.leave()}>
          {t.closed.message.charAt(0).toUpperCase() + t.closed.message.slice(1)}.
        </Notice>
      )}
      <label className="online-name">
        Your name
        <input value={me} maxLength={40} placeholder="Player" onChange={(e) => setMe(e.target.value)} />
      </label>
      {invited ? (
        <div className="online-row">
          <button type="button" className="primary" disabled={busy} onClick={() => void enter()}>
            Join the lobby
          </button>
          <button type="button" disabled={busy} onClick={() => setInvited(undefined)}>
            Cancel
          </button>
        </div>
      ) : (
        <>
          <section aria-label="Host a match">
            <h3>Host a match</h3>
            <p>The match runs on your computer. Play with people you trust: a host with a changed app could look at the other hand.</p>
            <div className="online-row">
              <button type="button" className="primary" disabled={busy || !!problem} onClick={() => void run(() => onlineApi.host(deck!.id, deck!.secondaryId ?? null, me.trim(), onLan))}>
                Open a lobby
              </button>
              <label className="check" title="Anyone on your network can join without the code">
                <input type="checkbox" checked={onLan} onChange={(e) => setOnLan(e.target.checked)} />
                Show it on my network
              </label>
            </div>
            {problem && <p className="online-hint">{problem}</p>}
          </section>
          <section aria-label="Join a match">
            <h3>Join a match</h3>
            <FindGame
              gameId={gameId}
              fixed={!onOtherGame}
              onFound={async (id, c) => {
                if (id === gameId && (await playerApi.current())?.game.id === id) return join(c);
                if (onOtherGame) return onOtherGame(id, c);
                setError("That lobby plays another game than this one.");
              }}
            />
          </section>
        </>
      )}
      {error && <Notice kind="error">{error}</Notice>}
    </div>
  );
}

/** Online play as a page of its own: for games without a designed front end, and for invites. */
export function OnlineScreen({ gameId, code, onOtherGame }: { gameId: string; code?: string; onOtherGame?: (id: string, code: string) => void }) {
  const online = useOnline();
  const [data, setData] = useState<{ snap: SetupSnapshot; decks: PlayerDeck[]; name: string } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [at, setAt] = useState("");
  useEffect(() => {
    void Promise.all([api.getSetup(), playerApi.decks(), playerApi.profile().catch(() => ({ name: "" }))]).then(
      ([snap, all, profile]) => setData({ snap, decks: all.filter((d) => d.kind !== "secondary" && d.cards.length > 0), name: profile.name }),
      (e) => setError(errorMessage(e)),
    );
  }, []);
  if (!data) return error ? <Notice kind="error">{error}</Notice> : <p className="muted">Loading…</p>;
  // In a lobby only decks for the host's format can be brought.
  const t = online?.table;
  const wanted = t && t.phase === "lobby" ? (t.terms.format ?? "") : null;
  const decks = wanted === null ? data.decks : data.decks.filter((d) => (d.formatId ?? "") === wanted);
  const deck = decks.find((d) => d.id === at) ?? decks[0];
  return (
    <div className="panel stack online-page">
      <h2>Play online</h2>
      {decks.length ? (
        <label>
          Your deck
          <select value={deck.id} onChange={(e) => setAt(e.target.value)}>
            {decks.map((d) => (
              <option key={d.id} value={d.id}>
                {d.name}
                {data.snap.rules.formats?.length ? ` (${formatName(data.snap.rules, d.formatId ?? "")})` : ""}
              </option>
            ))}
          </select>
        </label>
      ) : (
        <Notice>{wanted ? `You have no deck for ${formatName(data.snap.rules, wanted)} yet. Build one under Decks.` : "You have no decks yet. Build one under Decks."}</Notice>
      )}
      <OnlineLobby gameId={gameId} deck={deck} name={data.name} code={code} onOtherGame={onOtherGame} />
    </div>
  );
}
