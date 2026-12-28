// Before an online match: host one, or join one from this network or with an
// invite code. If the host plays a game or version this computer doesn't
// have, it can be fetched from the host and is installed like any other file:
// after the signature was checked and its publisher shown.
import { listen } from "@tauri-apps/api/event";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { api, errorMessage } from "../api/client";
import type { Card, DeckReport, SetupSnapshot } from "../api/types";
import { Notice } from "../components/ui";
import { Avatar } from "../frontend/ScreenRenderer";
import { playerApi, type InstallCheck, type PlayerDeck } from "../player/api";
import { formatName } from "../setup/formats";
import { hasFace, limitText, onlineApi, useOnline, waitText, type Found, type LobbyInfo, type OnlineState, type Relay, type SavedMatch, type TimeLimit } from "./model";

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

/** A match of this game that was left in the middle. */
function Unfinished({ match, onDone }: { match: SavedMatch; onDone: () => void }) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [code, setCode] = useState("");
  const [sure, setSure] = useState(false);
  const run = async (f: () => Promise<unknown>) => {
    setBusy(true);
    setError(null);
    try {
      await f();
      onDone();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <div className="online-card" role="group" aria-label="Unfinished match">
      <h3>Your match with {match.opponent}</h3>
      <p>
        It began on {new Date(match.began * 1000).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" })} and is not over.{" "}
        {match.hosting ? `When you go on, ${match.opponent} can come back too.` : `${match.opponent} runs it, so they have to open it as well.`}
      </p>
      <div className="online-row">
        <button type="button" className="primary" disabled={busy} onClick={() => void run(() => onlineApi.resume(code.trim() || null))}>
          Go on
        </button>
        {sure ? (
          <button type="button" className="danger" disabled={busy} onClick={() => void run(onlineApi.forget)}>
            Yes, give it up
          </button>
        ) : (
          <button type="button" disabled={busy} onClick={() => setSure(true)}>
            Give it up
          </button>
        )}
      </div>
      {sure && <p>The match is deleted from your computer and nobody wins it.</p>}
      {busy && <p role="status">{match.hosting ? "Opening the match…" : `Reaching ${match.opponent}…`}</p>}
      {error && <Notice kind="error">{error}</Notice>}
      {error && !match.hosting && (
        <label>
          If {match.opponent} sent you a new invite code for this match
          <input aria-label="New invite code" value={code} onChange={(e) => setCode(e.target.value)} spellCheck={false} autoComplete="off" />
        </label>
      )}
    </div>
  );
}

/** Which relay helps to reach players on other networks. */
function RelayChoice() {
  const [relay, setRelay] = useState<Relay | null>(null);
  const [url, setUrl] = useState("");
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    void onlineApi.relay().then(
      (r) => {
        setRelay(r);
        if (r?.kind === "own") setUrl(r.url);
      },
      () => undefined,
    );
  }, []);
  if (!relay) return null;
  const choose = (r: Relay) => {
    setRelay(r);
    setError(null);
    // An own relay counts once its address is there.
    if (r.kind === "own" && !r.url.trim()) return;
    void onlineApi.setRelay(r).then(
      (kept) => kept?.kind === "own" && setUrl(kept.url),
      (e) => setError(errorMessage(e)),
    );
  };
  return (
    <details className="online-more">
      <summary>Playing over the internet: {relay.kind === "off" ? "off" : relay.kind === "own" ? "my own relay" : "on"}</summary>
      <label>
        How players on other networks reach you
        <select
          value={relay.kind}
          onChange={(e) => {
            const kind = e.target.value as Relay["kind"];
            choose(kind === "own" ? { kind, url } : { kind });
          }}
        >
          <option value="public">Free public relays</option>
          <option value="own">My own relay</option>
          <option value="off">Not at all: only my network or VPN</option>
        </select>
      </label>
      {relay.kind === "own" && (
        <label>
          Its address
          <input value={url} placeholder="https://relay.example.com" onChange={(e) => setUrl(e.target.value)} onBlur={() => choose({ kind: "own", url })} spellCheck={false} autoComplete="off" />
        </label>
      )}
      <p>
        {relay.kind === "off"
          ? "No server on the internet is contacted."
          : "A relay is a server that introduces the two computers, and passes the match on if they can't reach each other directly. It sees both internet addresses, but the match itself is encrypted. It is contacted only when you open a lobby or use an invite code."}
      </p>
      {error && <Notice kind="error">{error}</Notice>}
    </details>
  );
}

const LIMITS: (TimeLimit | undefined)[] = [undefined, { kind: "turn", turn: 90, response: 30 }, { kind: "turn", turn: 180, response: 60 }, { kind: "match", total: 900 }, { kind: "match", total: 1800 }];
const WAITS = [60, 180, 600];

/** What was agreed besides the deck. */
const agreed = (o: OnlineState) => {
  const terms = o.table!.terms;
  return `${limitText(terms.timeLimit)}. Whoever drops out has ${waitText(terms)} to come back.`;
};

/** Who else is in the lobby: their picture in its outline, beside what is said about them. */
function Others({ online, children }: { online: OnlineState; children: ReactNode }) {
  const t = online.table!;
  const shown = t.players.flatMap((name, i) => (name && i !== t.seat && hasFace(t.faces[i]) ? [{ i, name, face: t.faces[i] }] : []));
  const [game, setGame] = useState<{ snap: SetupSnapshot; cards: Map<string, Card> } | null>(null);
  const wanted = shown.length > 0;
  useEffect(() => {
    if (!wanted) return;
    let live = true;
    // Without them the names still show.
    void Promise.all([api.getSetup(), api.listCards({})]).then(
      ([snap, cards]) => live && setGame({ snap, cards: new Map(cards.map((c) => [c.id, c])) }),
      () => undefined,
    );
    return () => {
      live = false;
    };
  }, [wanted]);
  return (
    <div className="online-who">
      {game &&
        shown.map((p) => (
          <span key={p.i} className="online-face" role="img" aria-label={`${p.name}'s picture`}>
            <Avatar profile={{ name: p.name, ...p.face }} host={game} />
          </span>
        ))}
      {children}
    </div>
  );
}

/** A lobby this player sits in. */
function Lobby({ online, deck, deckProblem }: { online: OnlineState; deck: PlayerDeck | undefined; deckProblem: string | null }) {
  const t = online.table!;
  const [copied, setCopied] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const run = (f: () => Promise<unknown>) => void f().then(() => setError(null), (e) => setError(errorMessage(e)));
  const others = t.players.filter((p, i) => p && i !== t.seat);
  return (
    <div className="online-card" role="group" aria-label="Lobby">
      {online.code ? (
        <>
          <h3>Your lobby is open</h3>
          {online.reach === "connecting" ? (
            <p role="status">Getting an invite code that works over the internet…</p>
          ) : (
            <p>
              Send this invite code to the other player.{online.onLan ? " On your own network they can also pick your lobby from the list." : ""}
              {online.reach === "network" ? " It works on your network or VPN only." : ""}
            </p>
          )}
          {online.reach === "noRelay" && <Notice kind="warning">No relay answers, so this code only works on your own network for now. If that changes, a new code shows here.</Notice>}
          {online.reach !== "connecting" && <textarea readOnly aria-label="Your invite code" rows={3} value={online.code} onFocus={(e) => e.target.select()} />}
          <div className="online-row">
            <button
              type="button"
              className="primary"
              disabled={online.reach === "connecting"}
              onClick={() => {
                const failed = () => setError("The code could not be copied. Select it and copy it yourself.");
                if (navigator.clipboard) void navigator.clipboard.writeText(online.code!).then(() => setCopied(online.code), failed);
                else failed();
              }}
            >
              {copied === online.code ? "Copied" : "Copy the code"}
            </button>
          </div>
          <Others online={online}>
            <p role="status">{others.length ? `${others.join(", ")} is here and picks a deck.` : "Waiting for a player…"}</p>
          </Others>
        </>
      ) : (
        <>
          <Others online={online}>
            <h3>{t.players[0] ? `${t.players[0]}'s lobby` : "Joining…"}</h3>
          </Others>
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
      <p>{agreed(online)}</p>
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
  const [limit, setLimit] = useState(0);
  const [wait, setWait] = useState(180);
  const [saved, setSaved] = useState<SavedMatch | null | undefined>(undefined);
  const lookForSaved = () => void onlineApi.saved().then((m) => setSaved(m ?? null), () => setSaved(null));
  const seated = !!online?.table && online.table.phase !== "closed";
  useEffect(() => {
    if (!seated) lookForSaved();
  }, [seated, gameId]);
  const [report, setReport] = useState<{ id: string; r: DeckReport; /** The problem is in the paired deck. */ paired?: boolean } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    if (!deck) return;
    let live = true;
    // The secondary deck it is paired with is brought along, and has to be right too.
    const all = [deck.id, ...(deck.secondaryId ? [deck.secondaryId] : [])].map((id) => api.checkDeck(id));
    void Promise.all(all).then((rs) => live && setReport({ id: deck.id, r: rs.find((r) => !r.valid) ?? rs[0], paired: rs[0].valid }), () => undefined);
    return () => {
      live = false;
    };
  }, [deck]);
  const problem = !deck ? "Pick a deck first." : report?.id === deck.id && !report.r.valid ? `${report.paired ? `The deck paired with “${deck.name}”` : `“${deck.name}”`} does not follow the deck rules yet.` : null;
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

  if (!online || saved === undefined) return <p>Loading…</p>;
  const t = online.table;
  if (t && t.phase !== "closed") return <Lobby online={online} deck={deck} deckProblem={problem} />;
  return (
    <div className="online-play">
      {t?.closed && (
        <Notice kind="warning" onDismiss={() => void onlineApi.leave()}>
          {t.closed.message.charAt(0).toUpperCase() + t.closed.message.slice(1)}.
        </Notice>
      )}
      {saved && <Unfinished match={saved} onDone={lookForSaved} />}
      {!saved && (
        <label className="online-name">
          Your name
          <input value={me} maxLength={40} placeholder="Player" onChange={(e) => setMe(e.target.value)} />
        </label>
      )}
      {saved ? null : invited ? (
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
              <button type="button" className="primary" disabled={busy || !!problem} onClick={() => void run(() => onlineApi.host(deck!.id, deck!.secondaryId ?? null, { name: me.trim(), onLan, timeLimit: LIMITS[limit] ?? null, wait }))}>
                Open a lobby
              </button>
              <label className="check" title="Anyone on your network can join without the code">
                <input type="checkbox" checked={onLan} onChange={(e) => setOnLan(e.target.checked)} />
                Show it on my network
              </label>
            </div>
            {problem && <p className="online-hint">{problem}</p>}
            <details className="online-more">
              <summary>
                {limitText(LIMITS[limit])}, {waitText({ wait })} to come back
              </summary>
              <label>
                Time to think
                <select value={limit} onChange={(e) => setLimit(Number(e.target.value))}>
                  {LIMITS.map((l, i) => (
                    <option key={i} value={i}>
                      {limitText(l)}
                    </option>
                  ))}
                </select>
              </label>
              <label>
                When someone drops out, the other may claim the win after
                <select value={wait} onChange={(e) => setWait(Number(e.target.value))}>
                  {WAITS.map((w) => (
                    <option key={w} value={w}>
                      {waitText({ wait: w })}
                    </option>
                  ))}
                </select>
              </label>
            </details>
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
      <RelayChoice />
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
