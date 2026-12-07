// Game Studio > Play: the game table. Two players share one device (hotseat)
// with the rules and hidden information enforced by the engine, or a
// developer plays both sides with every tool. The table's look and zone
// placement come from the game rules (`rules.table`); nothing here is
// specific to one game.
import { useCallback, useEffect, useMemo, useState, type CSSProperties, type DragEvent } from "react";
import { Navigate } from "react-router-dom";
import { api, assetUrl, errorMessage } from "../api/client";
import type {
  BenchView,
  Card,
  Deck,
  DeckReport,
  MatchCardView,
  MatchCommand,
  MatchView,
  MatchZoneView,
  SetupSnapshot,
  TableArea,
  TableLayout,
  Viewer,
  ZoneDisplay,
} from "../api/types";
import { Notice, PageHeader, Section } from "../components/ui";
import { CardFace } from "../render/CardFace";
import { checkAll } from "./DeckBuilder";
import { ChoicePanel, DeckChoice, Inspector, cardName, deckSize, expand, optionLabel, playerName, type Ctx } from "./TestBench";
import { useApp } from "../state/AppContext";

type Mode = "hotseat" | "test";

interface SavedSetup {
  deckIds: [string, string];
  mode: Mode;
  seed: string;
  firstPlayer: string;
  allowInvalid: boolean;
}

const EMPTY: SavedSetup = { deckIds: ["", ""], mode: "hotseat", seed: "", firstPlayer: "", allowInvalid: false };
const storageKey = (projectId: string) => `table-setup:${projectId}`;

function loadSetup(projectId: string): SavedSetup {
  try {
    const raw = localStorage.getItem(storageKey(projectId));
    if (!raw) return EMPTY;
    const s = JSON.parse(raw) as Partial<SavedSetup>;
    const ids = Array.isArray(s.deckIds) && s.deckIds.length === 2 ? (s.deckIds.map((x) => (typeof x === "string" ? x : "")) as [string, string]) : EMPTY.deckIds;
    return { deckIds: ids, mode: s.mode === "test" ? "test" : "hotseat", seed: s.seed ?? "", firstPlayer: s.firstPlayer ?? "", allowInvalid: s.allowInvalid === true };
  } catch {
    return EMPTY;
  }
}

// ------------------------------------------------------------ layout rules

/** Where a zone sits on its owner's side: by the rules' table layout, else by role. */
export function zoneArea(z: Pick<MatchZoneView, "zone" | "role">, layout: TableLayout | undefined): Exclude<TableArea, "auto"> {
  const set = layout?.zones?.[z.zone]?.area;
  if (set && set !== "auto") return set;
  return z.role === "hand" ? "edge" : z.role === "play" ? "main" : "side";
}

/** How a zone's cards are drawn: by the rules' table layout, else by role. */
export function zoneDisplay(z: Pick<MatchZoneView, "zone" | "role">, layout: TableLayout | undefined): Exclude<ZoneDisplay, "auto"> {
  const set = layout?.zones?.[z.zone]?.display;
  if (set && set !== "auto") return set;
  return z.role === "deck" || z.role === "discard" ? "pile" : z.role === "hand" ? "fan" : "row";
}

/** CSS variables for the table's theme. Unset fields fall back to the app's look in the stylesheet. */
export function themeStyle(layout: TableLayout | undefined): CSSProperties {
  const t = layout?.theme ?? {};
  const v: Record<string, string> = {};
  if (t.backgroundColor) v["--table-bg"] = t.backgroundColor;
  if (t.backgroundAssetId) {
    v["--table-bg-image"] = `url("${assetUrl(t.backgroundAssetId)}")`;
    const fit = t.backgroundFit ?? "cover";
    v["--table-bg-size"] = fit === "tile" ? "auto" : fit;
    v["--table-bg-repeat"] = fit === "tile" ? "repeat" : "no-repeat";
  }
  if (t.matColor) v["--table-mat"] = t.matColor;
  if (t.matAssetId) v["--table-mat-image"] = `url("${assetUrl(t.matAssetId)}")`;
  if (t.zoneColor) v["--table-zone"] = t.zoneColor;
  if (t.zoneBorderColor) v["--table-zone-border"] = t.zoneBorderColor;
  if (t.textColor) v["--table-text"] = t.textColor;
  if (t.accentColor) v["--table-accent"] = t.accentColor;
  if (t.fontFamily) v["--table-font"] = `"${t.fontFamily}", var(--font, system-ui)`;
  return v as CSSProperties;
}

// ------------------------------------------------------------ table pieces

interface TableCtx extends Ctx {
  layout: TableLayout | undefined;
  act: (cmd: MatchCommand, player?: number) => void;
  /** Card being dragged from a hand. */
  dragging: number | null;
  setDragging: (i: number | null) => void;
}

function CardBack({ layout, label }: { layout: TableLayout | undefined; label?: string }) {
  return layout?.cardBackAssetId ? (
    <img className="table-back" src={assetUrl(layout.cardBackAssetId)} alt={label ?? "Card back"} draggable={false} />
  ) : (
    <span className="table-back table-back-plain" role="img" aria-label={label ?? "Card back"} />
  );
}

function TableCard({ c, ctx, draggable }: { c: MatchCardView; ctx: TableCtx; draggable: boolean }) {
  const printed = c.hidden ? undefined : ctx.cards.get(c.cardId);
  const face: Card | null = printed ? { ...printed, name: c.name, values: c.values } : null;
  const choosable = ctx.choosing !== null && ctx.view.choice?.options.some((o) => o.type === "card" && o.instance === c.instance);
  const cls = ["table-card", ctx.selected === c.instance ? "selected" : "", choosable ? "choosable" : "", ctx.choosing?.has(c.instance) ? "picked" : "", c.tapped ? "tapped" : ""].join(" ");
  const name = cardName(c);
  return (
    <li className="table-slot">
      <button
        type="button"
        className={cls}
        aria-label={`${name} (#${c.instance})`}
        aria-pressed={ctx.selected === c.instance}
        title={name}
        draggable={draggable}
        onDragStart={(e) => {
          e.dataTransfer.setData("text/plain", String(c.instance));
          e.dataTransfer.effectAllowed = "move";
          ctx.setDragging(c.instance);
        }}
        onDragEnd={() => ctx.setDragging(null)}
        onClick={() => ctx.onSelect(c)}
      >
        {c.hidden ? <CardBack layout={ctx.layout} label="Face-down card" /> : face ? <CardFace card={face} snap={ctx.snap} fallback={<span className="table-card-text">{name}</span>} /> : <span className="table-card-text">{name}</span>}
        {(c.faceDown && !c.hidden) || c.token || Object.keys(c.counters).length > 0 ? (
          <span className="table-card-badges">
            {c.faceDown && !c.hidden && <span className="badge">face down</span>}
            {c.token && <span className="badge">token</span>}
            {Object.entries(c.counters).map(([k, n]) => (
              <span key={k} className="badge">
                {k} {n}
              </span>
            ))}
          </span>
        ) : null}
      </button>
    </li>
  );
}

function TableZone({ z, ctx }: { z: MatchZoneView; ctx: TableCtx }) {
  const display = zoneDisplay(z, ctx.layout);
  const label = `${z.name}${z.owner === null ? "" : ` of ${playerName(z.owner)}`}`;
  const [over, setOver] = useState(false);
  // A card dragged from a hand can be dropped on a zone it may be played to.
  const dragged = ctx.dragging !== null ? ctx.view.zones.flatMap((h) => (h.role === "hand" ? h.cards ?? [] : [])).find((x) => x.instance === ctx.dragging) : undefined;
  const ty = dragged ? ctx.snap.cardTypes.find((t) => t.id === dragged.cardTypeId) : undefined;
  const allowed = ty?.data.restrictions.playZones.length ? ty.data.restrictions.playZones : ctx.snap.rules.zones.filter((x) => x.role === "play").map((x) => x.id);
  const droppable = !!dragged && (z.owner === null || z.owner === dragged.controller) && allowed.includes(z.zone);
  const onDrop = (e: DragEvent) => {
    e.preventDefault();
    setOver(false);
    const instance = Number(e.dataTransfer.getData("text/plain"));
    ctx.setDragging(null);
    if (!droppable || !Number.isFinite(instance) || !dragged) return;
    ctx.act({ type: "playCard", instance, zone: z.zone, payment: [] }, dragged.controller);
  };
  const devDraw = z.role === "deck" && z.owner !== null && ctx.view.developerMode;
  const cards = z.cards;
  return (
    <section
      className={`table-zone display-${display} role-${z.role}${droppable ? " droppable" : ""}${over && droppable ? " over" : ""}`}
      aria-label={label}
      onDragOver={(e) => {
        if (!droppable) return;
        e.preventDefault();
        setOver(true);
      }}
      onDragLeave={() => setOver(false)}
      onDrop={onDrop}
    >
      <header className="table-zone-head">
        <span>{z.name}</span>
        <span className="table-count" aria-label={`${label}: ${z.count} ${z.count === 1 ? "card" : "cards"}`}>
          {z.count}
        </span>
        {devDraw && (
          <button type="button" className="small" onClick={() => ctx.act({ type: "draw", player: z.owner!, count: 1 })}>
            Draw
          </button>
        )}
      </header>
      {display === "pile" ? (
        <div className="table-pile">
          {z.count === 0 ? (
            <span className="table-empty">Empty</span>
          ) : cards && cards.length > 0 && z.role !== "deck" ? (
            <ul className="plain-list">
              <TableCard c={cards[0]} ctx={ctx} draggable={false} />
            </ul>
          ) : (
            <CardBack layout={ctx.layout} label={`${label}: ${z.count} face-down cards`} />
          )}
        </div>
      ) : cards === null ? (
        <ul className={`table-cards ${display}`} aria-label={`${z.count} face-down cards`}>
          {Array.from({ length: Math.min(z.count, 12) }, (_, i) => (
            <li key={i} className="table-slot">
              <CardBack layout={ctx.layout} />
            </li>
          ))}
        </ul>
      ) : cards.length === 0 ? (
        <span className="table-empty">{droppable ? "Drop here to play" : "Empty"}</span>
      ) : (
        <ul className={`table-cards ${display}`}>
          {cards.map((c) => (
            <TableCard key={c.instance} c={c} ctx={ctx} draggable={z.role === "hand" && (c.controller === ctx.seat || ctx.view.developerMode)} />
          ))}
        </ul>
      )}
    </section>
  );
}

function Side({ player, zones, ctx, far }: { player: MatchView["players"][number]; zones: MatchZoneView[]; ctx: TableCtx; far: boolean }) {
  const { view } = ctx;
  const area = (a: Exclude<TableArea, "auto">) => zones.filter((z) => zoneArea(z, ctx.layout) === a);
  const edge = area("edge");
  const header = (
    <div className="table-side-head">
      <strong>{playerName(player.index)}</strong>
      {view.activePlayer === player.index && <span className="badge good">their turn</span>}
      {player.outcome && <span className={`badge ${player.outcome.type === "won" ? "good" : "bad"}`}>{player.outcome.type}</span>}
      {player.resources.map((r) => (
        <span key={r.id} className="table-amount">
          {r.name} <strong aria-label={`${r.name} of ${playerName(player.index)}`}>{r.value}</strong>
          {view.developerMode && (
            <>
              <button type="button" className="small" aria-label={`Lower ${r.name} of ${playerName(player.index)}`} onClick={() => ctx.act({ type: "adjustResource", player: player.index, resource: r.id, amount: -1 })}>
                −
              </button>
              <button type="button" className="small" aria-label={`Raise ${r.name} of ${playerName(player.index)}`} onClick={() => ctx.act({ type: "adjustResource", player: player.index, resource: r.id, amount: 1 })}>
                +
              </button>
            </>
          )}
        </span>
      ))}
      {player.pools
        .filter((x) => x.value !== 0)
        .map((x) => (
          <span key={x.id} className="table-amount">
            {x.name} pool <strong>{x.value}</strong>
          </span>
        ))}
    </div>
  );
  const edgeRow = edge.length > 0 && (
    <div className="table-edge">
      {edge.map((z) => (
        <TableZone key={z.zone} z={z} ctx={ctx} />
      ))}
    </div>
  );
  return (
    <section className={`table-side${far ? " far" : " near"}${view.activePlayer === player.index ? " active" : ""}`} aria-label={`${playerName(player.index)}'s side`}>
      {far ? edgeRow : header}
      <div className="table-mat">
        <div className="table-main">
          {area("main").map((z) => (
            <TableZone key={z.zone} z={z} ctx={ctx} />
          ))}
        </div>
        <div className="table-column">
          {area("side").map((z) => (
            <TableZone key={z.zone} z={z} ctx={ctx} />
          ))}
        </div>
      </div>
      {far ? header : edgeRow}
    </section>
  );
}

// ------------------------------------------------------------ screen

export function GameTable() {
  const { project } = useApp();
  const projectId = project?.summary.id ?? "";
  const [snap, setSnap] = useState<SetupSnapshot | null>(null);
  const [cards, setCards] = useState<Card[]>([]);
  const [decks, setDecks] = useState<Deck[]>([]);
  const [reports, setReports] = useState<Record<string, DeckReport>>({});
  const [setup, setSetup] = useState<SavedSetup>(EMPTY);
  const [table, setTable] = useState<BenchView | null>(null);
  const [seat, setSeat] = useState(0);
  const [seeAll, setSeeAll] = useState(false);
  // Hotseat: false until the player at the device confirms who they are.
  const [revealed, setRevealed] = useState(true);
  const [followTurn, setFollowTurn] = useState(true);
  const [selected, setSelected] = useState<number | null>(null);
  const [picked, setPicked] = useState<Set<number>>(new Set());
  const [dragging, setDragging] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [loaded, setLoaded] = useState(false);

  const developer = table?.view.developerMode ?? false;
  const viewer: Viewer = developer && seeAll ? { type: "developer" } : { type: "player", player: seat };

  const load = useCallback(async () => {
    if (!projectId) return;
    setError(null);
    try {
      const [s, c, saved] = await Promise.all([api.getSetup(), api.listCards({}), api.listDecks()]);
      setSnap(s);
      setCards(c);
      setDecks(saved);
      setReports(await checkAll(saved));
      setSetup(loadSetup(projectId));
      // A running match is shown from the seat of whoever must act: no hand is shown until they take the device.
      const peek = await api.tableMatchView({ type: "player", player: 0 });
      if (peek) {
        setSeat(peek.toAct);
        setRevealed(false);
        setTable(peek.toAct === 0 ? peek : await api.tableMatchView({ type: "player", player: peek.toAct }));
      } else setTable(null);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setLoaded(true);
    }
  }, [projectId]);

  useEffect(() => {
    void load();
  }, [load]);

  const saveSetup = (s: SavedSetup) => {
    setSetup(s);
    if (projectId) localStorage.setItem(storageKey(projectId), JSON.stringify(s));
  };

  const run = useCallback(
    async (f: () => Promise<BenchView | null>) => {
      setBusy(true);
      setError(null);
      try {
        const v = await f();
        setTable(v);
        setPicked(new Set());
        if (v && selected !== null && !v.view.zones.some((z) => z.cards?.some((c) => c.instance === selected))) setSelected(null);
        if (v && v.view.developerMode && followTurn && v.toAct !== seat) setSeat(v.toAct);
      } catch (e) {
        setError(errorMessage(e));
      } finally {
        setBusy(false);
      }
    },
    [selected, followTurn, seat],
  );

  // The view changes with the seat (and "see everything" in testing).
  useEffect(() => {
    if (!table) return;
    void (async () => {
      try {
        setTable(await api.tableMatchView(viewer));
      } catch (e) {
        setError(errorMessage(e));
      }
    })();
  }, [seat, seeAll]);

  const cardMap = useMemo(() => new Map(cards.map((c) => [c.id, c])), [cards]);

  if (!project) return <Navigate to="/projects" replace />;
  if (!loaded || !snap) return <p className="muted">{error ?? "Loading…"}</p>;

  const layout = snap.rules.table;

  if (!table) {
    const chosen = setup.deckIds.map((id) => decks.find((d) => d.id === id));
    const invalid = chosen.some((d) => d && reports[d.id] && !reports[d.id].valid);
    const testing = setup.mode === "test";
    const canStart = chosen.every((d) => d && deckSize(d) > 0) && (!invalid || (testing && setup.allowInvalid));
    const start = () =>
      run(async () => {
        const [s, c, saved] = await Promise.all([api.getSetup(), api.listCards({}), api.listDecks()]);
        setSnap(s);
        setCards(c);
        setDecks(saved);
        const rs = await checkAll(saved);
        setReports(rs);
        const ds = setup.deckIds.map((id) => saved.find((d) => d.id === id));
        if (ds.some((d) => !d)) throw new Error("A chosen deck no longer exists. Pick the decks again.");
        const [a, b] = ds as [Deck, Deck];
        const broken = [a, b].filter((d) => rs[d.id] && !rs[d.id].valid);
        if (broken.length > 0 && !(testing && setup.allowInvalid)) {
          throw new Error(`${broken.map((d) => `"${d.name}"`).join(" and ")} ${broken.length === 1 ? "breaks" : "break"} the deck rules. Fix it in the Deck Builder${testing ? ', or tick "Allow decks that break the rules"' : ""}.`);
        }
        const seed = setup.seed.trim() ? Number(setup.seed) : null;
        const firstPlayer = setup.firstPlayer === "" ? null : Number(setup.firstPlayer);
        const decksIds = [expand(a.cards, c), expand(b.cards, c)];
        // Start from Player 1's seat; the hand-over screen then asks for whoever acts first.
        setSeat(0);
        setSeeAll(false);
        setRevealed(true);
        return api.startTableMatch({ decks: decksIds, seed, firstPlayer, developer: testing }, { type: "player", player: 0 });
      });
    return (
      <div className="stack">
        <PageHeader title="Play" subtitle="Play a match of this game at the table: two players on one device, or test both sides yourself." />
        {!snap.rulesConfigured && <Notice kind="warning">This project has no game rules yet. Set up zones and phases in <a href="#/setup">Game setup</a> first.</Notice>}
        {decks.length === 0 ? (
          <Notice>
            This project has no decks yet. Build two in the <a href="#/decks">Deck Builder</a>.
          </Notice>
        ) : (
          <div className="grid-2">
            {[0, 1].map((i) => (
              <DeckChoice
                key={i}
                index={i}
                decks={decks}
                reports={reports}
                value={setup.deckIds[i]}
                onChange={(id) => saveSetup({ ...setup, deckIds: (i === 0 ? [id, setup.deckIds[1]] : [setup.deckIds[0], id]) as [string, string] })}
              />
            ))}
          </div>
        )}
        <Section title="Match">
          <div className="segmented" role="group" aria-label="How to play">
            <button type="button" aria-pressed={!testing} onClick={() => saveSetup({ ...setup, mode: "hotseat" })}>
              Two players, one device
            </button>
            <button type="button" aria-pressed={testing} onClick={() => saveSetup({ ...setup, mode: "test" })}>
              Developer testing
            </button>
          </div>
          <p className="muted small">
            {testing
              ? "You play both sides with every developer tool: see both hands, draw, move cards and change values."
              : "Players take turns at the device. Each sees only their own hand; the table asks to pass the device when the other player must act."}
          </p>
          <div className="row wrap">
            <label>
              Goes first
              <select aria-label="Goes first" value={setup.firstPlayer} onChange={(e) => saveSetup({ ...setup, firstPlayer: e.target.value })}>
                <option value="">As the rules say</option>
                <option value="0">Player 1</option>
                <option value="1">Player 2</option>
              </select>
            </label>
            {testing && (
              <>
                <label>
                  Seed
                  <input aria-label="Seed" inputMode="numeric" placeholder="random" value={setup.seed} onChange={(e) => saveSetup({ ...setup, seed: e.target.value.replace(/\D/g, "") })} />
                </label>
                <label className="check">
                  <input type="checkbox" checked={setup.allowInvalid} onChange={(e) => saveSetup({ ...setup, allowInvalid: e.target.checked })} />
                  Allow decks that break the rules
                </label>
              </>
            )}
            <button type="button" className="primary" disabled={busy || !canStart} onClick={() => void start()}>
              Start match
            </button>
          </div>
          {invalid && !(testing && setup.allowInvalid) && <p className="small danger-text">A chosen deck breaks the deck rules. Fix it in the Deck Builder.</p>}
        </Section>
        {error && <Notice kind="error">{error}</Notice>}
      </div>
    );
  }

  const view = table.view;
  const finished = view.status.type === "finished" ? view.status : null;
  // Hotseat: the device must change hands before anything private is shown.
  const handOver = !developer && !finished && (table.toAct !== seat || !revealed);
  const act = (cmd: MatchCommand, player?: number) => void run(() => api.tableMatchCommand(player ?? seat, cmd, viewer));
  const ctx: TableCtx = {
    snap,
    cards: cardMap,
    view,
    seat,
    selected,
    choosing: view.choice ? picked : null,
    layout,
    act,
    dragging,
    setDragging,
    onSelect: (c) => {
      if (view.choice?.options.some((o) => o.type === "card" && o.instance === c.instance)) {
        const next = new Set(picked);
        if (next.has(c.instance)) next.delete(c.instance);
        else {
          if (view.choice.max === 1) next.clear();
          next.add(c.instance);
        }
        setPicked(next);
      }
      setSelected(c.instance);
    },
  };
  const selectedCard = view.zones.flatMap((z) => z.cards ?? []).find((c) => c.instance === selected) ?? null;
  const zonesOf = (owner: number | null) => view.zones.filter((z) => z.owner === owner);
  const others = view.players.filter((p) => p.index !== seat);
  const me = view.players.find((p) => p.index === seat) ?? view.players[0];
  const myTurn = developer || view.activePlayer === seat;
  const restart = () =>
    run(async () => {
      const [s, c] = await Promise.all([api.getSetup(), api.listCards({})]);
      setSnap(s);
      setCards(c);
      return api.restartTableMatch(viewer);
    });
  const endMatch = () =>
    run(async () => {
      await api.endTableMatch();
      return null;
    });

  return (
    <div className="game-table" style={themeStyle(layout)}>
      <div className="table-bar" role="toolbar" aria-label="Turn">
        <strong>Turn {view.turn}</strong>
        <span>{playerName(view.activePlayer)}'s turn</span>
        <ol className="table-phases" aria-label="Phases">
          {snap.rules.phases.map((p, i) => (
            <li key={p.id} className={i === view.phase.index ? "current" : undefined} aria-current={i === view.phase.index ? "step" : undefined}>
              {p.name}
            </li>
          ))}
        </ol>
        <span className="spacer" />
        <button type="button" disabled={busy || !!finished || !myTurn || !!view.priority || !!view.choice} onClick={() => act({ type: "nextPhase" }, view.activePlayer)}>
          Next phase
        </button>
        <button type="button" disabled={busy || !!finished || !myTurn || !!view.priority || !!view.choice} onClick={() => act({ type: "endTurn" }, view.activePlayer)}>
          End turn
        </button>
        <button type="button" disabled={busy || !!finished || handOver} onClick={() => act({ type: "concede" }, seat)}>
          Concede
        </button>
        <button type="button" disabled={busy} title="Same decks, dealt again, with the project as it is now" onClick={() => void restart()}>
          Restart
        </button>
        <button type="button" disabled={busy} onClick={() => void endMatch()}>
          New match
        </button>
      </div>
      {developer && (
        <div className="table-bar table-dev" role="group" aria-label="Developer testing">
          <span>Acting as</span>
          <div className="segmented" role="group" aria-label="Acting player">
            {view.players.map((p) => (
              <button key={p.index} type="button" aria-pressed={seat === p.index} onClick={() => setSeat(p.index)}>
                {playerName(p.index)}
              </button>
            ))}
          </div>
          <label className="check">
            <input type="checkbox" checked={followTurn} onChange={(e) => setFollowTurn(e.target.checked)} />
            Follow the turn
          </label>
          <label className="check">
            <input type="checkbox" checked={seeAll} onChange={(e) => setSeeAll(e.target.checked)} />
            See both hands
          </label>
          <span className="muted small">seed {table.seed}</span>
        </div>
      )}
      {finished && (
        <Notice kind="success">
          Match over: {finished.winners.length ? `${finished.winners.map(playerName).join(" and ")} won` : "no winner"} ({finished.reason}).
        </Notice>
      )}
      {table.error && !handOver && <Notice kind="error">{table.error}</Notice>}
      {error && <Notice kind="error">{error}</Notice>}

      {handOver ? (
        <div className="table-handover" role="dialog" aria-modal="true" aria-label="Pass the device">
          <h2>Pass the device to {playerName(table.toAct)}</h2>
          <p>
            {view.choice ? `${playerName(table.toAct)} has a choice to make.` : view.priority ? `${playerName(table.toAct)} may respond.` : `It is ${playerName(table.toAct)}'s turn.`}
            {table.toAct !== seat && ` ${playerName(seat)}, look away.`}
          </p>
          <button type="button" className="primary" onClick={() => {
              setSeat(table.toAct);
              setRevealed(true);
            }}
          >
            I'm {playerName(table.toAct)}, show my cards
          </button>
        </div>
      ) : (
        <div className="table-layout">
          <div className="table-surface">
            {others.map((p) => (
              <Side key={p.index} player={p} zones={zonesOf(p.index)} ctx={ctx} far />
            ))}
            <div className="table-shared" aria-label="Middle of the table">
              {zonesOf(null).map((z) => (
                <TableZone key={z.zone} z={z} ctx={ctx} />
              ))}
              {view.stack.length > 0 && (
                <section className="table-stack" aria-label="Waiting to resolve">
                  <strong>Waiting to resolve</strong>
                  <ol className="plain-list small">
                    {[...view.stack].reverse().map((e) => (
                      <li key={e.id}>
                        <strong>{e.ability}</strong> ({playerName(e.controller)}){e.text ? `: ${e.text}` : ""}
                        {e.respondsTo !== null && <span className="muted"> · in response to {view.stack.find((x) => x.id === e.respondsTo)?.ability ?? "an ability that is gone"}</span>}
                        {e.targets.map((t) => (
                          <div key={t.key} className="muted">
                            {t.key}: {t.values.map(optionLabel).join(", ") || "none"}
                          </div>
                        ))}
                      </li>
                    ))}
                  </ol>
                </section>
              )}
            </div>
            <Side player={me} zones={zonesOf(me.index)} ctx={ctx} far={false} />
          </div>
          <aside className="table-panel stack">
            {view.choice && <ChoicePanel view={view} picked={picked} setPicked={setPicked} act={act} />}
            {!view.choice && view.priority && (
              <div className="panel bench-choice" role="region" aria-label="Respond">
                <p>
                  <strong>{playerName(view.priority.player)}</strong> may respond to {view.stack.length ? <strong>{view.stack[view.stack.length - 1].ability}</strong> : <>the end of the {view.phase.name} phase</>}: play a Response-speed card, use a Response-speed ability, or pass.
                </p>
                <button type="button" className="primary" disabled={busy} onClick={() => act({ type: "pass" }, view.priority!.player)}>
                  Pass
                </button>
              </div>
            )}
            {selectedCard ? <Inspector c={selectedCard} ctx={ctx} act={act} zones={view.zones} /> : <p className="muted small panel">Click a card to see it. Drag a card from your hand onto a zone to play it.</p>}
            <section className="panel" aria-label="Match log">
              <h3>Log</h3>
              <ol className="plain-list small bench-log" reversed>
                {[...view.log].reverse().map((l) => (
                  <li key={l.seq}>
                    <span className="muted">T{l.turn}</span> {l.text}
                  </li>
                ))}
              </ol>
            </section>
          </aside>
        </div>
      )}
    </div>
  );
}
