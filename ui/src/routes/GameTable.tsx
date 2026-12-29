// Game Studio > Play: the game table. Two players share one device (hotseat)
// with the rules and hidden information enforced by the engine, or a
// developer plays both sides with every tool. The table's look and zone
// placement come from the game rules (`rules.table`); nothing here is
// specific to one game.
import { BossBar } from "../table/boss";
import { DressProvider, dressOf } from "../progression/lookArt";
import { deckStyleOf } from "../progression/goals";
import { newsMayHaveCome } from "../progression/NewsToasts";
import { StatesBar } from "../table/states";
import { useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Navigate, useNavigate, useSearchParams } from "react-router-dom";
import { api, assetUrl, errorMessage } from "../api/client";
import type {
  BenchSetup,
  BenchView,
  Card,
  Deck,
  DeckReport,
  MatchCommand,
  SetupItem,
  SetupSnapshot,
  Viewer,
} from "../api/types";
import { Notice, PageHeader, Section } from "../components/ui";
import { checkAll } from "./DeckBuilder";
import { FightPanel } from "../table/fight";
import { SecretPanel } from "../table/secret";
import { DecisionOverlay, decisionSeconds } from "../table/DecisionOverlay";
import { ChoicePanel, DeckChoice, Inspector, deckLooks, deckSize, expand, leaderOf, opponentFits, pickDeck, playerName, secondaryCards, secondaryMismatch, secondaryOf, secondaryReady } from "./TestBench";
import { CardBack, StackList, TableFontFace, TableSurface, themeStyle, type PlayAsk, type TableCtx } from "../table/TableRenderer";
import { InStyle } from "../hub/Styled";
import { FullHeight, Handover, MatchMenu, PlayerFace, RealmsSurface, useLogOpen, withBackdrop } from "../table/RealmsTable";
import { PlayPick } from "../table/PlayPick";
import { tableConnection, type MatchConnection } from "../table/connection";
import { PuzzleBar } from "../puzzles/PuzzleBar";
import { puzzleApi, type PuzzleHost } from "../puzzles/model";
import { TutorialGuide } from "../tutorials/TutorialGuide";
import { tutorialApi, type TutorialHost } from "../tutorials/model";
import { RecapButton } from "../table/MatchRecap";
import { WatchButton } from "../theater/ReplayTheater";
import { ComputerStatus, ComputerStudy, MatchLog, OpponentPicker, asSeatChoice, opponentDeck, seatsForStart, useComputerTurns, LossReportPanel } from "../table/computer";
import { choiceOpponentId, opponentChoice, type OpponentData, type SeatChoice } from "../opponents/model";
import { chosenTableLook, tableLookFor } from "../frontend/model";
import { Avatar } from "../frontend/ScreenRenderer";
import { hasFace, type Face } from "../online/model";
import { hiddenHandOptions } from "../table/HandPick";

/** The player's place at an online match (src/online). */
export interface OnlineSeat {
  seat: number;
  conn: MatchConnection;
  /** The match as the host showed it last. */
  live: BenchView;
  /** Above the table: who is away, and whether the match checked out. */
  note?: ReactNode;
  /** The players' pictures and outlines, by seat. */
  faces: Face[];
}

/**
 * The screen shown while someone else must act. Hotseat: "pass the device"
 * with a button for the next player. Online (Phase 8): "waiting for" with no
 * button. One state, so both modes behave the same.
 */
export function WaitingScreen({ mode, player, reason, away, onReady }: { mode: "handover" | "waiting"; player: string; reason: "turn" | "choice" | "respond" | "block" | "place"; away: string | null; onReady?: () => void }) {
  const why = reason === "choice" ? `${player} has a choice to make.` : reason === "respond" ? `${player} may respond.` : reason === "block" ? `${player} is attacked and may block.` : reason === "place" ? `${player} places cards face down.` : `It is ${player}'s turn.`;
  return (
    <div className="table-handover" role="dialog" aria-modal="true" aria-label={mode === "handover" ? "Pass the device" : "Waiting"}>
      <h2>{mode === "handover" ? `Pass the device to ${player}` : `Waiting for ${player}`}</h2>
      <p>
        {why}
        {mode === "handover" && away && ` ${away}, look away.`}
      </p>
      {mode === "handover" && onReady && (
        <button type="button" className="primary" onClick={onReady}>
          I'm {player}, show my cards
        </button>
      )}
    </div>
  );
}

export { themeStyle, zoneArea, zoneDisplay } from "../table/TableRenderer";
import { useApp } from "../state/AppContext";
import { animationsEnabled, setAnimationsEnabled, useTableVisuals } from "../vfx/useTableVisuals";
import { BossFighters, brokenDecks, HandOverButtons, moreSeats, MoreSeats, moreSeatsReady, teamActs, TeamsLine, turnWords, withBossSeats, withMoreSeats, winnersWords, type MoreSeat } from "../table/seats";
import { useMusic, useTableSounds } from "../audio/useGameSounds";
import { SoundToggle } from "../audio/SoundSettingsPanel";
import { TableArrows } from "../table/Arrows";
import { useMatchTools } from "../table/MatchPanel";
import { bringsDeck, type Scenario } from "../scenarios/model";
import { effectiveHoverZoom, hoverZoomEnabled, setHoverZoomEnabled } from "../table/battle";
import { running } from "../shop/dates";
import { FormatSelect } from "../setup/FormatSelect";
import { decksFor, formatName, liveFormat, snapFor } from "../setup/formats";

type Mode = "hotseat" | "test";

interface SavedSetup {
  deckIds: [string, string];
  names: [string, string];
  alwaysAsk: boolean;
  mode: Mode;
  seed: string;
  firstPlayer: string;
  allowInvalid: boolean;
  /** The computer plays Player 2 at this level, or as a creator-made opponent (`opp:<id>`); empty: a person does. */
  computer: SeatChoice;
  /** Secondary deck ids (games with a secondary deck rule); empty: none. */
  secondaryIds: [string, string];
  /** The third player and on, in games for more than two. */
  more?: MoreSeat[];
  /** How many players fight a boss together (missing: as many as the game has). */
  fighters?: number;
  /** Decisions have the rules' time limit (off: no limit this match). */
  timer: boolean;
  /** Start from this scenario's board (not in the published game); empty: a fresh deal. */
  scenario: string;
  /** The format to play; empty or missing: the main one. */
  format?: string;
}

const EMPTY: SavedSetup = { deckIds: ["", ""], secondaryIds: ["", ""], names: ["", ""], alwaysAsk: false, mode: "hotseat", seed: "", firstPlayer: "", allowInvalid: false, computer: "", timer: true, scenario: "" };

/** The seat of the only person in a match against the computer (else null). */
const humanSeat = (v: BenchView) => {
  if (!v.ai?.length) return null;
  const people = v.view.players.filter((p) => !v.ai!.some((a) => a.player === p.index));
  // Several people share the device: it changes hands between them.
  return people.length > 1 ? null : (people[0]?.index ?? 0);
};
const storageKey = (projectId: string) => `table-setup:${projectId}`;

function loadSetup(projectId: string): SavedSetup {
  try {
    const raw = localStorage.getItem(storageKey(projectId));
    if (!raw) return EMPTY;
    const s = JSON.parse(raw) as Partial<SavedSetup>;
    const ids = Array.isArray(s.deckIds) && s.deckIds.length === 2 ? (s.deckIds.map((x) => (typeof x === "string" ? x : "")) as [string, string]) : EMPTY.deckIds;
    const names = Array.isArray(s.names) && s.names.length === 2 ? (s.names.map((x) => (typeof x === "string" ? x.slice(0, 40) : "")) as [string, string]) : EMPTY.names;
    const second = Array.isArray(s.secondaryIds) && s.secondaryIds.length === 2 ? (s.secondaryIds.map((x) => (typeof x === "string" ? x : "")) as [string, string]) : EMPTY.secondaryIds;
    return { deckIds: ids, secondaryIds: second, names, alwaysAsk: s.alwaysAsk === true, mode: s.mode === "test" ? "test" : "hotseat", seed: s.seed ?? "", firstPlayer: s.firstPlayer ?? "", allowInvalid: s.allowInvalid === true, computer: asSeatChoice(s.computer), timer: s.timer !== false, scenario: typeof s.scenario === "string" ? s.scenario : "", ...(typeof s.format === "string" && s.format ? { format: s.format } : {}), ...(Array.isArray(s.more) ? { more: s.more } : {}), ...(typeof s.fighters === "number" ? { fighters: s.fighters } : {}) };
  } catch {
    return EMPTY;
  }
}

// ------------------------------------------------------------ screen

export function GameTable() {
  const { project } = useApp();
  // "Play against it" from AI Opponents: start the saved setup at once.
  const [params, setParams] = useSearchParams();
  const navigate = useNavigate();
  if (!project) return <Navigate to="/projects" replace />;
  return <PlayTable projectId={project.summary.id} autoStart={params.get("start") === "1"} onAutoStarted={() => setParams({}, { replace: true })} puzzles={{ start: puzzleApi.start, keep: puzzleApi.keepSolution, leave: (id) => navigate(`/scenarios/${id}`), leaveLabel: "Back to the scenario" }} tutorials={{ start: tutorialApi.start, next: tutorialApi.next, leave: (id) => navigate(`/scenarios/${id}`), leaveLabel: "Back to the scenario" }} />;
}

/** The match screen. `player`: inside Homebrew Player (no developer testing, no editors to point at). */
/**
 * `afterMatch`: called once a match is over; its text is shown under the
 * result (the Player uses it for packs a match earned). Keep it stable.
 */
export function PlayTable({
  projectId,
  player = false,
  header,
  afterMatch,
  autoStart = false,
  onAutoStarted,
  preset,
  onEnded,
  onLeave,
  staged = false,
  defaultName,
  puzzles,
  tutorials,
  online,
}: {
  /** An online match: this player's seat only, and the host runs it. */
  online?: OnlineSeat;
  /** What to do around a tutorial on the table. */
  tutorials?: TutorialHost;
  /** What to do around a puzzle on the table. */
  puzzles?: PuzzleHost;
  /** Player 1's name when none was typed (the player's profile name). */
  defaultName?: string;
  /** A front end's play button: who plays the other side ("computer" with an optional creator-made opponent). */
  preset?: { mode?: "choose" | "hotseat" | "computer"; opponent?: string; /** Both decks, picked already. */ decks?: [string, string]; /** A deck only the opponent has. */ rival?: Deck; /** The secondary deck it is paired with. */ rivalSecond?: Deck; /** Any choice for Player 2 (not only a creator-made opponent). */ computer?: SeatChoice };
  /** The match was ended from the table; missing: the setup shows for another. */
  onEnded?: () => void;
  /** Away from the table; a match that is not over waits. */
  onLeave?: () => void;
  /** The match belongs to a campaign, run, tournament or event: it is fought once, with the decks given (no Restart, no New match). */
  staged?: boolean;
  projectId: string;
  player?: boolean;
  header?: ReactNode;
  afterMatch?: () => Promise<string | null>;
  autoStart?: boolean;
  onAutoStarted?: () => void;
}) {
  const conn = online?.conn ?? tableConnection;
  /** The seat of the only person at this device (else null). */
  const ownSeat = (v: BenchView) => (online ? online.seat : humanSeat(v));
  const autoRun = useRef<(() => void) | null>(null);
  /** Starting by itself is tried once: a refused match shows why. */
  const autoDone = useRef(false);
  const [game, setGame] = useState<SetupSnapshot | null>(null);
  const [cards, setCards] = useState<Card[]>([]);
  const [allDecks, setDecks] = useState<Deck[]>([]);
  const [reports, setReports] = useState<Record<string, DeckReport>>({});
  const [setup, setSetup] = useState<SavedSetup>(EMPTY);
  const [table, setTable] = useState<BenchView | null>(null);
  const [seat, setSeat] = useState(0);
  const [seeAll, setSeeAll] = useState(false);
  // Hotseat: false until the player at the device confirms who they are.
  const [revealed, setRevealed] = useState(true);
  // Commands in a saved match that can be resumed (none: null).
  const [saved, setSaved] = useState<number | null>(null);
  const [followTurn, setFollowTurn] = useState(true);
  const [selected, setSelected] = useState<number | null>(null);
  const [picked, setPicked] = useState<Set<number>>(new Set());
  const [dragging, setDragging] = useState<number | null>(null);
  // A dropped card that needs picks (a card to go on, payment, materials).
  const [playAsk, setPlayAsk] = useState<PlayAsk | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [loaded, setLoaded] = useState(false);
  const [afterText, setAfterText] = useState<{ seed: number; text: string } | null>(null);
  const isOver = table?.view.status.type === "finished";
  const seedNow = table?.seed;
  useEffect(() => {
    if (!afterMatch || !isOver || seedNow === undefined) return;
    let live = true;
    afterMatch()
      .then((t) => {
        if (live) newsMayHaveCome();
        if (live && t) setAfterText({ seed: seedNow, text: t });
      })
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [afterMatch, isOver, seedNow]);

  // The game and the decks as the chosen format has them (a running match keeps its own).
  const format = game ? liveFormat(game.rules, table ? table.format : setup.format) : "";
  const snap = useMemo(() => game && snapFor(game, format), [game, format]);
  const decks = useMemo(() => (game ? decksFor(game.rules, allDecks, format) : allDecks), [game, allDecks, format]);

  const developer = table?.view.developerMode ?? false;
  const viewer: Viewer = developer && seeAll ? { type: "developer" } : { type: "player", player: seat };

  /** The game's decks, and the one only the chosen opponent has. */
  const listAll = async () => [...(await api.listDecks()), ...[preset?.rival, preset?.rivalSecond].filter((d): d is Deck => !!d)];
  const load = useCallback(async () => {
    if (!projectId) return;
    setError(null);
    try {
      const [s, c, saved] = await Promise.all([api.getSetup(), api.listCards({}), listAll()]);
      setGame(s);
      setCards(c);
      setDecks(saved);
      setReports(await checkAll(saved));
      const stored = loadSetup(projectId);
      if (preset?.mode === "hotseat") stored.computer = "";
      else if (preset?.mode === "computer") stored.computer = preset.opponent && s.aiOpponents.some((o) => o.id === preset.opponent) ? opponentChoice(preset.opponent) : stored.computer && !choiceOpponentId(stored.computer) ? stored.computer : "normal";
      if (preset?.mode === "computer" && preset.opponent) {
        const deck = opponentDeck(s.aiOpponents.find((o) => o.id === preset.opponent) as SetupItem<OpponentData> | undefined);
        const its = saved.find((d) => d.id === deck);
        if (its) {
          Object.assign(stored, pickDeck(stored, 1, its.id, saved));
          if (secondaryMismatch(its, secondaryOf(stored.secondaryIds[1], saved, s), s)) stored.secondaryIds[1] = "";
          stored.format = its.formatId ?? "";
        }
      }
      if (preset?.computer) stored.computer = asSeatChoice(preset.computer);
      if (preset?.decks) {
        preset.decks.forEach((id, i) => {
          Object.assign(stored, pickDeck(stored, i, id, saved));
          // One from an earlier match that is built for another leader.
          if (secondaryMismatch(saved.find((d) => d.id === id), secondaryOf(stored.secondaryIds[i], saved, s), s)) stored.secondaryIds[i] = "";
        });
        stored.format = saved.find((d) => d.id === preset.decks![0])?.formatId ?? "";
        // A quick match: nothing from an earlier, more special setup.
        Object.assign(stored, { mode: "hotseat", scenario: "", seed: "" });
      }
      if (defaultName && !stored.names[0].trim()) stored.names = [defaultName.slice(0, 40), stored.names[1]];
      setSetup(stored);
      // A running match is shown from the seat of whoever must act: no hand is shown until they take the device.
      const peek = await conn.view({ type: "player", player: 0 });
      const human = peek ? ownSeat(peek) : null;
      if (peek && human !== null) {
        // Against the computer: always the person's own seat, no hand-over.
        setSeat(human);
        setRevealed(true);
        setTable(human === 0 ? peek : await conn.view({ type: "player", player: human }));
      } else if (peek) {
        setSeat(peek.toAct);
        setRevealed(false);
        setTable(peek.toAct === 0 ? peek : await conn.view({ type: "player", player: peek.toAct }));
      } else {
        setTable(null);
        setSaved(await api.savedTableMatch());
      }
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

  // On the Realms table the details lie over the board, so they go away once
  // the card has left where it was.
  const spot = useRef<{ card: number | null; zone?: string }>({ card: null });
  useEffect(() => {
    const at = table?.view.zones.find((z) => z.cards?.some((c) => c.instance === selected));
    const zone = at && `${at.owner}:${at.zone}`;
    const was = spot.current;
    spot.current = { card: selected, zone };
    if (selected !== null && was.card === selected && was.zone !== zone && snap && tableLookFor(snap.rules, chosenTableLook(projectId))?.mode === "realms") setSelected(null);
  }, [table, selected]);
  const run = useCallback(
    async (f: () => Promise<BenchView | null>) => {
      setBusy(true);
      setError(null);
      try {
        const v = await f();
        setTable(v);
        setPicked(new Set());
        if (v && selected !== null && !v.view.zones.some((z) => z.cards?.some((c) => c.instance === selected))) setSelected(null);
        if (v && v.view.developerMode && followTurn && v.toAct !== seat && !v.ai?.some((a) => a.player === v.toAct)) setSeat(v.toAct);
      } catch (e) {
        setError(errorMessage(e));
      } finally {
        setBusy(false);
      }
    },
    [selected, followTurn, seat],
  );

  // Online, the host sends every change.
  const live = online?.live;
  useEffect(() => {
    if (live && loaded) setTable(live);
  }, [live, loaded]);

  // The view changes with the seat (and "see everything" in testing).
  useEffect(() => {
    if (!table) return;
    void (async () => {
      try {
        setTable(await conn.view(viewer));
      } catch (e) {
        setError(errorMessage(e));
      }
    })();
  }, [seat, seeAll]);

  const act = (cmd: MatchCommand, player?: number) => void run(() => conn.send(player ?? seat, cmd, viewer, table?.view.version));
  // Hotseat: the device must change hands before anything private is shown.
  // Against the computer the person keeps the device: no hand-over.
  const handOver = !!table && !developer && !isOver && ownSeat(table) === null && !table.ai?.some((a) => a.player === table.toAct) && (table.toAct !== seat || !revealed);
  const tools = useMatchTools({
    place: "table",
    table,
    viewer,
    busy,
    player: developer && table ? table.toAct : seat,
    // A puzzle is for the player to solve; a tutorial says what to do itself.
    coach: !online && !table?.puzzle && (!table?.tutorial || table.tutorial.state === "done") && (!player || !!snap?.rules.table?.coach),
    notes: !player,
    covered: handOver,
    noteName: () => {
      const names = setup.deckIds.map((id) => decks.find((d) => d.id === id)?.name).filter(Boolean);
      return `${names.length === 2 ? `${names[0]} vs ${names[1]}` : "Match"}, playtest notes`;
    },
    onView: setTable,
    act,
  });

  // The computer moves on its own whenever it has to act.
  // A puzzle ends with the turn: nobody plays on.
  useComputerTurns(table, busy, tools.paused || table?.puzzle?.state === "failed", () => void run(() => conn.aiStep(viewer)));

  const cardMap = useMemo(() => new Map(cards.map((c) => [c.id, c])), [cards]);
  const tableRef = useRef<HTMLDivElement>(null);
  const [animations, setAnimations] = useState(animationsEnabled);
  const [hoverZoomOn, setHoverZoomOn] = useState(hoverZoomEnabled);
  // Pop-ups the player sent to the side panel (by what they were showing).
  const [logOpen, setLogOpen] = useLogOpen();
  const face = useContext(PlayerFace);
  const [popupAside, setPopupAside] = useState<string | null>(null);
  useTableVisuals(tableRef, table?.view, snap, cardMap, animations);
  useTableSounds(table?.view, snap, cardMap);
  useMusic(snap?.rules.sound?.battleMusic, !!table);

  useEffect(() => {
    if (!autoStart || !loaded || !snap || autoDone.current) return;
    autoDone.current = true;
    const go = autoRun.current;
    autoRun.current = null;
    onAutoStarted?.();
    if (go) go();
    else if (table) setError("A match is already in progress. End it to start a new one.");
  }, [autoStart, loaded, snap]);

  if (!loaded || !game || !snap) return <p className="muted">{error ?? "Loading…"}</p>;

  // A table look the player picked in the front end's Settings, else the main table.
  const layout = tableLookFor(snap.rules, chosenTableLook(projectId));

  if (!table) {
    const scenario = player ? undefined : (snap.scenarios as Scenario[]).find((x) => x.id === setup.scenario);
    // Players whose deck the scenario brings pick none here.
    const scenarioDecks = (p: number) => !!scenario && bringsDeck(scenario.data, p, snap);
    const brings = [0, 1].map(scenarioDecks);
    const chosen = setup.deckIds.map((id) => decks.find((d) => d.id === id));
    const chosenSecond = setup.secondaryIds.map((id) => secondaryOf(id, decks, snap));
    // A boss is fought by one to three players on one team.
    const seated = withBossSeats(snap, ["", setup.computer], setup.fighters);
    const more = moreSeats(setup.more, seated.rules.players, scenarioDecks);
    const invalid = [...chosen, ...chosenSecond].some((d, i) => d && !brings[i % 2] && reports[d.id] && !reports[d.id].valid) || brokenDecks(more, decks, reports, snap).length > 0;
    const testing = !player && setup.mode === "test";
    const people = [setup.computer, ...more.map((x) => x.computer)].filter((c) => !c).length + 1;
    const canStart = moreSeatsReady(more, decks, snap, !!scenario) && chosen.every((d, i) => brings[i] || (d && deckSize(d) > 0)) && (!!scenario || secondaryReady(setup.secondaryIds, decks, snap, setup.deckIds)) && (!invalid || (testing && setup.allowInvalid));
    const start = () =>
      run(async () => {
        const [rules, c, all] = await Promise.all([api.getSetup(), api.listCards({}), listAll()]);
        const f = liveFormat(rules.rules, setup.format);
        const s = snapFor(rules, f);
        const saved = decksFor(rules.rules, all, f);
        setGame(rules);
        setCards(c);
        setDecks(all);
        const rs = await checkAll(saved);
        setReports(rs);
        const ds = setup.deckIds.map((id, i) => (brings[i] ? undefined : saved.find((d) => d.id === id)));
        if (ds.some((d, i) => !d && !brings[i])) throw new Error("A chosen deck no longer exists. Pick the decks again.");
        const [a, b] = ds;
        if (!scenario && !secondaryReady(setup.secondaryIds, saved, s, setup.deckIds)) throw new Error(`Pick a ${s.rules.deck.secondary?.label || "secondary"} deck for each player that fits their main deck.`);
        // An event that is on dresses the table, unless the player picked a table of their own.
        const evening = chosenTableLook(projectId) ? undefined : (s.rules.live?.events ?? []).find((e) => running(e.dates) && (e.tableBackground?.scene || e.tableBackground?.imageAssetId))?.tableBackground;
        const seconds = setup.secondaryIds.map((id) => secondaryOf(id, saved, s)).filter((d): d is Deck => !!d);
        const others = moreSeats(setup.more, withBossSeats(s, ["", setup.computer], setup.fighters).rules.players, scenarioDecks);
        const broken = [...[a, b, ...seconds].filter((d): d is Deck => !!d && !!rs[d.id] && !rs[d.id].valid), ...brokenDecks(others, saved, rs, s)];
        if (broken.length > 0 && !(testing && setup.allowInvalid)) {
          throw new Error(`${broken.map((d) => `"${d.name}"`).join(" and ")} ${broken.length === 1 ? "breaks" : "break"} the deck rules. ${player ? "Pick another deck" : "Fix it in the Deck Builder"}${testing ? ', or tick "Allow decks that break the rules"' : ""}.`);
        }
        const seed = setup.seed.trim() ? Number(setup.seed) : null;
        const firstPlayer = setup.firstPlayer === "" || Number(setup.firstPlayer) >= others.length + 2 ? null : Number(setup.firstPlayer);
        const decksIds = [a, b].map((d) => (d ? expand(d.cards, c) : []));
        const secondary = secondaryCards(setup.secondaryIds, saved, c, s);
        // Start from Player 1's seat; the hand-over screen then asks for whoever acts first.
        setSeat(0);
        setSeeAll(false);
        setRevealed(true);
        const who = seatsForStart(["", setup.computer], s.aiOpponents as SetupItem<OpponentData>[]);
        const level = who.levels[1];
        const seats: NonNullable<BenchSetup["seats"]> = setup.names.map((name, i) => ({ name: name.trim() || (i === 1 && level ? "Computer" : ""), ...(i === 1 && level ? { ai: level } : {}), ...deckStyleOf(ds[i], s.rules), ...deckLooks([a, b][i], secondaryOf(setup.secondaryIds[i], saved, s)) }));
        return conn.start(
          withMoreSeats({ decks: decksIds, leaders: [a, b].map((d) => (d ? leaderOf(d, c, s) : null)), ...(scenario ? { scenario: scenario.id } : {}), ...(secondary.length > 0 ? { secondary } : {}), seed, firstPlayer, developer: testing, alwaysAsk: setup.alwaysAsk, seats: seats.some((x) => x.name || x.ai || x.style || x.prints || x.secondaryPrints) ? seats : [], ...(who.opponents ? { opponents: who.opponents } : {}), ...(f ? { format: f } : {}), ...(evening ? { background: evening } : {}) }, others, saved, c, s),
          { type: "player", player: 0 },
        );
      });
    // In words: a deck may be fine and only lack its second one.
    const lacksSecond = !scenario && !secondaryReady(setup.secondaryIds, decks, snap, setup.deckIds);
    if (autoStart) autoRun.current = () => (canStart ? void start() : setError(lacksSecond ? `Pick a ${snap.rules.deck.secondary?.label || "secondary"} deck for each player that fits their main deck.` : "Pick two decks that follow the deck rules to start the match."));
    return (
      <div className="stack">
        {header ?? <PageHeader title="Play" subtitle="Play a match of this game at the table: two players on one device, or test both sides yourself." />}
        {!player && !snap.rulesConfigured && <Notice kind="warning">This project has no game rules yet. Set up zones and phases in <a href="#/setup">Game setup</a> first.</Notice>}
        {allDecks.length === 0 && !brings.every(Boolean) ? (
          player ? (
            <Notice>This game has no decks yet. Build two under Decks.</Notice>
          ) : (
            <Notice>
              This project has no decks yet. Build two in the <a href="#/decks">Deck Builder</a>.
            </Notice>
          )
        ) : (
          <>
            <div className="row wrap">
              <FormatSelect rules={game.rules} value={format} onChange={(id) => saveSetup({ ...setup, format: id, computer: opponentFits(setup.computer, id, snap, allDecks) ? setup.computer : "" })} />
            </div>
            {decks.length === 0 && !brings.every(Boolean) && (
              <Notice>
                No deck is built for {formatName(game.rules, format)} yet. {player ? "Build one under Decks" : <>Build one in the <a href="#/decks">Deck Builder</a></>}, or pick another format.
              </Notice>
            )}
            <div className="grid-2">
              {[0, 1].map((i) => brings[i] ? (
                <div key={i} className="panel stack" aria-label={`${playerName(i)} setup`}>
                  <h3>{playerName(i)}</h3>
                  <p className="muted">Their deck comes from the scenario.</p>
                </div>
              ) : (
                <DeckChoice
                  key={i}
                  index={i}
                  decks={i === 0 && preset?.rival ? decks.filter((d) => d.id !== preset.rival!.id && d.id !== preset.rivalSecond?.id) : decks}
                  cards={cardMap}
                  reports={reports}
                  value={setup.deckIds[i]}
                  editLink={!player}
                  onChange={(id) => saveSetup(pickDeck(setup, i, id, decks))}
                  secondary={snap.rules.deck.secondary ? { rule: snap.rules.deck.secondary, snap, value: setup.secondaryIds[i], onChange: (id) => saveSetup({ ...setup, secondaryIds: (i === 0 ? [id, setup.secondaryIds[1]] : [setup.secondaryIds[0], id]) as [string, string] }) } : undefined}
                />
              ))}
            </div>
          </>
        )}
        {decks.length > 0 && <MoreSeats snap={snap} decks={decks} cards={cardMap} reports={reports} seats={more} names editLink={!player} onChange={(m) => saveSetup({ ...setup, more: m })} />}
        {saved !== null && (
          <Notice kind="info">
            A match in progress was saved ({saved} {saved === 1 ? "action" : "actions"}).{" "}
            <button type="button" className="link" disabled={busy} onClick={() => void run(async () => {
              const v = await api.resumeTableMatch({ type: "player", player: 0 });
              setSaved(null);
              const human = humanSeat(v);
              const at = human ?? v.toAct;
              setSeat(at);
              setRevealed(v.view.developerMode || human !== null);
              return at === 0 ? v : conn.view({ type: "player", player: at });
            })}>
              Resume it
            </button>{" "}
            <button type="button" className="link" disabled={busy} onClick={() => void (async () => {
              await api.discardSavedTableMatch();
              setSaved(null);
            })()}>
              Discard it
            </button>
          </Notice>
        )}
        <Section title="Match">
          {!player && (
          <div className="segmented" role="group" aria-label="How to play">
            <button type="button" aria-pressed={!testing} onClick={() => saveSetup({ ...setup, mode: "hotseat" })}>
              {more.length > 0 ? `${people === 1 ? "1 player" : `${people} players`}, one device` : "Two players, one device"}
            </button>
            <button type="button" aria-pressed={testing} onClick={() => saveSetup({ ...setup, mode: "test" })}>
              Developer testing
            </button>
          </div>
          )}
          <p className="muted small">
            {testing
              ? setup.computer
                ? "You play Player 1 with every developer tool; the computer plays Player 2 on its own (you can still act for it)."
                : "You play both sides with every developer tool: see both hands, draw, move cards and change values."
              : setup.computer
                ? people > 1
                  ? "You play on one device against the computer, which sees only what a player would. The table asks to pass the device when another player must act."
                  : "You play Player 1 against the computer. It sees only what a player would: never your hand or the order of a deck."
                : "Players take turns at the device. Each sees only their own hand; the table asks to pass the device when the other player must act."}
          </p>
          <TeamsLine snap={seated} />
          <div className="row wrap">
            {[0, 1].map((i) => (
              <label key={i}>
                {playerName(i)} name
                <input
                  aria-label={`${playerName(i)} name`}
                  placeholder={i === 1 && setup.computer ? (snap.aiOpponents.find((o) => o.id === choiceOpponentId(setup.computer))?.name ?? "Computer") : playerName(i)}
                  maxLength={40}
                  value={setup.names[i]}
                  onChange={(e) => saveSetup({ ...setup, names: (i === 0 ? [e.target.value, setup.names[1]] : [setup.names[0], e.target.value]) as [string, string] })}
                />
              </label>
            ))}
            <OpponentPicker
              label="Player 2 is played by"
              value={setup.computer}
              opponents={snap.aiOpponents as SetupItem<OpponentData>[]}
              nameOf={(id) => snap.resources.find((r) => r.id === id)?.name ?? snap.elements.find((e) => e.id === id)?.name ?? id}
              deckName={(id) => allDecks.find((d) => d.id === id)?.name}
              onChange={(v, o) => {
                const deck = opponentDeck(o);
                const its = allDecks.find((d) => d.id === deck);
                // An opponent with a deck of its own plays that deck's format.
                saveSetup({ ...(its ? { ...pickDeck(setup, 1, its.id, allDecks), format: its.formatId ?? "" } : setup), computer: v });
              }}
            />
            <BossFighters snap={snap} choices={["", setup.computer]} value={setup.fighters} onChange={(fighters) => saveSetup({ ...setup, fighters })} />
            {!player && snap.scenarios.length > 0 && (
              <label>
                Start from
                <select aria-label="Start from" value={scenario?.id ?? ""} onChange={(e) => saveSetup({ ...setup, scenario: e.target.value })}>
                  <option value="">A fresh deal</option>
                  {snap.scenarios.map((x) => (
                    <option key={x.id} value={x.id}>
                      {x.name}
                    </option>
                  ))}
                </select>
              </label>
            )}
            <label>
              Goes first
              <select aria-label="Goes first" disabled={!!scenario} title={scenario ? "The scenario says whose turn it is" : undefined} value={scenario || Number(setup.firstPlayer) >= more.length + 2 ? "" : setup.firstPlayer} onChange={(e) => saveSetup({ ...setup, firstPlayer: e.target.value })}>
                <option value="">As the rules say</option>
                {Array.from({ length: more.length + 2 }, (_, i) => (
                  <option key={i} value={i}>
                    {playerName(i)}
                  </option>
                ))}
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
            <label className="check" title="Players are asked at every chance to respond, even when the rules skip players with nothing to play">
              <input type="checkbox" checked={setup.alwaysAsk} onChange={(e) => saveSetup({ ...setup, alwaysAsk: e.target.checked })} />
              Always ask before skipping a response
            </label>
            {decisionSeconds(snap) > 0 && (
              <label className="check" title="When time runs out, a &quot;you may&quot; is declined, an optional pick is skipped, and anything else is picked at random">
                <input type="checkbox" checked={setup.timer} onChange={(e) => saveSetup({ ...setup, timer: e.target.checked })} />
                Decision timer ({decisionSeconds(snap)} seconds)
              </label>
            )}
            <button type="button" className="primary" disabled={busy || !canStart} onClick={() => void start()}>
              Start match
            </button>
          </div>
          {invalid && !(testing && setup.allowInvalid) && <p className="small danger-text">A chosen deck breaks the deck rules. {player ? "Pick another deck." : "Fix it in the Deck Builder."}</p>}
        </Section>
        {error && <Notice kind="error">{error}</Notice>}
      </div>
    );
  }

  const view = table.view;
  const puzzle = table.puzzle;
  const tutorial = table.tutorial;
  const finished = view.status.type === "finished" ? view.status : null;
  const ctx: TableCtx = {
    snap,
    cards: cardMap,
    view,
    seat,
    selected,
    choosing: view.choice ? picked : null,
    layout,
    hoverZoom: effectiveHoverZoom(layout, hoverZoomOn),
    act,
    help: tools.help,
    playable: tools.playable,
    usable: tools.usable,
    coached: tools.coached,
    dragging,
    setDragging,
    askPlay: setPlayAsk,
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
  // Hotseat: buttons follow the engine's list of what this player may do now.
  const can = view.actions;
  const canNext = developer ? !view.priority && !view.choice && !view.fight && !view.secret?.picking.length : !!can?.nextPhase;
  const canEnd = developer ? !view.priority && !view.choice && !view.fight && !view.secret?.picking.length : !!can?.endTurn;
  const nameOf = (p: number) => view.players[p]?.name || playerName(p);
  // The game's "pop-ups in the middle of the screen" setting: choices,
  // responding and the result show over the table instead of in the side panel.
  // A person's decision always shows in the middle of the screen, with the
  // rules' time limit unless the match turned the timer off.
  const choice = view.choice;
  const choiceByComputer = !!choice && !!table.ai?.some((a) => a.player === choice.player);
  const choiceElsewhere = !!choice && !!online && choice.player !== online.seat;
  const centerChoice = !!choice && !choiceByComputer && !choiceElsewhere;
  const timerSeconds = setup.timer && !online && !puzzle && !tutorial && choice && choice.options.length > 0 ? decisionSeconds(snap) : 0;
  const popupKey = finished ? `end:${table.seed}` : view.choice ? null : view.priority ? `respond:${view.version}` : null;
  const popup = !!layout?.centerPopups && !(puzzle && finished) && popupKey !== null && popupAside !== popupKey;
  const dresses = view.players.map((p) => dressOf(snap.rules, p.style));
  // Cards to pick from another player's hand lie there in that player's sleeves.
  const choiceBack = (
    <DressProvider dresses={dresses}>
      <CardBack layout={layout} owner={hiddenHandOptions(view)[0]?.zone?.owner} label="Face-down card" />
    </DressProvider>
  );
  // Online, everybody's own picture; a player without one shows as on any table.
  const faces: Record<number, ReactNode> = {};
  online?.faces.forEach((f, p) => {
    if (hasFace(f)) faces[p] = <Avatar profile={{ name: nameOf(p), ...f }} host={{ cards: cardMap, snap }} />;
  });
  // The options of somebody else's choice are theirs; only a developer may answer for the computer.
  const choiceOfOther = choiceElsewhere || (choiceByComputer && !developer);
  const choicePanel = choice && <ChoicePanel view={view} picked={picked} setPicked={setPicked} act={act} cardBack={choiceBack} />;
  const prompts = (
    <>
      {choice && choiceOfOther && <p className="panel bench-choice">{nameOf(choice.player)} is choosing.</p>}
      {choice && !centerChoice && !choiceOfOther && choicePanel}
      {!view.choice && view.priority && (
        <div className="panel bench-choice" role="region" aria-label="Respond">
          <p>
            <strong>{online ? nameOf(view.priority.player) : playerName(view.priority.player)}</strong> may respond to {view.stack.length ? <strong>{view.stack[view.stack.length - 1].ability}</strong> : <>the end of the {view.phase.name} phase</>}: play a Response-speed card, use a Response-speed ability, or pass.
          </p>
          <button type="button" data-tutorial-button="pass" className="primary" disabled={busy || (!developer && !can?.pass)} onClick={() => act({ type: "pass" }, view.priority!.player)}>
            Pass
          </button>
        </div>
      )}
      <FightPanel view={view} act={act} busy={busy} />
      <SecretPanel view={view} seat={seat} act={act} nameOf={nameOf} busy={busy} />
    </>
  );
  const restart = () =>
    run(async () => {
      const [s, c] = await Promise.all([api.getSetup(), api.listCards({})]);
      setGame(s);
      setCards(c);
      return conn.restart(viewer);
    });
  const endMatch = () =>
    run(async () => {
      await conn.end();
      onEnded?.();
      return null;
    });

  const startPuzzle = (id: string) =>
    void run(async () => {
      const v = await puzzles!.start(id);
      setSeat(v.puzzle?.player ?? 0);
      setSelected(null);
      return v;
    });
  const startTutorial = (id: string) =>
    void run(async () => {
      const v = await tutorials!.start(id);
      setSeat(0);
      setSelected(null);
      return v;
    });
  const leaveTutorial = (id: string) =>
    void run(async () => {
      await conn.end();
      tutorials!.leave(id);
      return null;
    });
  const leavePuzzle = (id: string) =>
    void run(async () => {
      await conn.end();
      puzzles!.leave(id);
      return null;
    });

  // The parts of the screen, placed by the table that is drawn.
  const phases = (
    <ol className="table-phases" aria-label="Phases">
      {snap.rules.phases.map((p, i) => (
        <li key={p.id} className={i === view.phase.index ? "current" : undefined} aria-current={i === view.phase.index ? "step" : undefined}>
          {p.name}
        </li>
      ))}
    </ol>
  );
  const drawButton = view.draw?.mode === "manual" && view.draw.left > 0 && (developer || can?.draw) && (
  <button type="button" data-tutorial-button="draw" className="primary" disabled={busy || !!finished} onClick={() => act({ type: "drawCard" }, view.activePlayer)} title="Or click your deck">
    Draw ({view.draw.left} left)
  </button>
);
  const handOverButtons = <HandOverButtons view={view} disabled={busy || !!finished || (!developer && seat !== view.activePlayer)} nameOf={nameOf} onHandOver={(p) => act({ type: "handOver", player: p }, view.activePlayer)} />;
  const matchButtons = !puzzle && !tutorial && (
  <>
    <button type="button" disabled={busy || !!finished || handOver} onClick={() => act({ type: "concede" }, seat)}>
      Concede
    </button>
    {!online && !staged && (
      <>
        <button type="button" disabled={busy} title={player ? "Same decks, dealt again" : "Same decks, dealt again, with the project as it is now"} onClick={() => void restart()}>
          Restart
        </button>
        <button type="button" disabled={busy} onClick={() => void endMatch()}>
          New match
        </button>
      </>
    )}
  </>
);
  const switches = (
    <>
      <label className="check" title="Play visual effects when cards are played, act or are destroyed">
        <input
          type="checkbox"
          checked={animations}
          onChange={(e) => {
            setAnimations(e.target.checked);
            setAnimationsEnabled(e.target.checked);
          }}
        />
        Animations
      </label>
      <SoundToggle />
      <label className="check" title="Show a card large when the pointer rests on it, so it is easy to read">
        <input
          type="checkbox"
          checked={hoverZoomOn}
          onChange={(e) => {
            setHoverZoomOn(e.target.checked);
            setHoverZoomEnabled(e.target.checked);
          }}
        />
        Enlarge on hover
      </label>
    </>
  );
  const lessons = (
    <>
      {tutorial && tutorials && <TutorialGuide tutorial={tutorial} host={{ ...tutorials, leave: leaveTutorial }} busy={busy} onNext={() => void run(() => tutorials.next(viewer))} onStart={startTutorial} />}
      {puzzle && puzzles && <PuzzleBar puzzle={puzzle} host={{ ...puzzles, leave: leavePuzzle }} busy={busy} onStart={startPuzzle} />}
    </>
  );
  const devBar = developer && (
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
      {view.players.length > 2 ? "See every hand" : "See both hands"}
    </label>
    <span className="muted small">seed {table.seed}</span>
  </div>
);
  const waiting = (
    <WaitingScreen
      mode="handover"
      player={nameOf(table.toAct)}
      reason={view.choice ? "choice" : view.priority ? "respond" : view.fight?.step === "blockers" ? "block" : view.secret?.picking.length ? "place" : "turn"}
      away={table.toAct !== seat ? nameOf(seat) : null}
      onReady={() => {
        setSeat(table.toAct);
        setRevealed(true);
      }}
    />
  );
  const arrowsAndChoice = (
    <>
      {tools.help.arrows && <TableArrows root={tableRef} view={view} picked={choice ? picked : null} />}
      {centerChoice && choice && (
        <DecisionOverlay title="Choice" seconds={timerSeconds} paused={busy || tools.paused} decisionKey={`${view.version}:${choice.prompt}`} onTimeout={() => act({ type: "timeOut" }, choice.player)}>
          {choicePanel}
        </DecisionOverlay>
      )}
    </>
  );
  const recapRow = !online && (
    <div className="row recap-row">
      <RecapButton key={table.seed} place="table" />
      {!player && <WatchButton source={{ type: "match", place: "table" }} projectId={projectId} seat={seat} title={view.players.map((p) => nameOf(p.index)).join(" vs ")} />}
    </div>
  );

  if (layout?.mode === "realms") {
    const mine = ownSeat(table);
    const yours = !developer && view.activePlayer === (mine ?? seat);
    const next = snap.rules.phases[view.phase.index + 1]?.name;
    const winners = finished?.winners ?? [];
    const result = !finished ? "" : mine === null || developer ? (winners.length ? winnersWords(view, winners, nameOf) : "No winner") : winners.includes(mine) ? "Victory" : winners.length ? "Defeat" : "Draw";
    // Why the player's own side won or lost, over what ended the match for everybody.
    const own = mine === null || developer ? null : view.players[mine]?.outcome;
    const why = !finished ? "" : own && own.type === (result === "Victory" ? "won" : "lost") ? (own.reason === "conceded" ? "You conceded" : own.reason) : finished.reason;
    const resultKey = `end:${table.seed}`;
    const foe = (p: number) => {
      const name = table.ai?.find((a) => a.player === p)?.name;
      return name ? (snap.aiOpponents.find((o) => o.name === name)?.data as OpponentData | undefined)?.iconAssetId : undefined;
    };
    const portraits: Record<number, ReactNode> = { ...faces };
    for (const p of view.players) {
      const picture = foe(p.index);
      if (picture) portraits[p.index] = <img src={assetUrl(picture)} alt="" draggable={false} />;
      else if (face && !online && p.index === (mine ?? 0)) portraits[p.index] = face;
    }
    const passing = !!view.priority && !view.choice;
    const canPass = passing && !busy && (developer || !!can?.pass);
    const big = passing ? "pass" : !canNext && canEnd ? "end" : "next";
    const nextButton = (cls: string) => (
      <button type="button" className={cls} data-tutorial-button="nextPhase" aria-label="Next phase" disabled={busy || !!finished || !canNext} onClick={() => act({ type: "nextPhase" }, developer ? view.activePlayer : seat)}>
        <span>Next phase</span>
        {next && canNext && <small>{next}</small>}
      </button>
    );
    const endButton = (cls: string) => (
      <button type="button" className={cls} data-tutorial-button="endTurn" disabled={busy || !!finished || !canEnd} onClick={() => act({ type: "endTurn" }, developer ? view.activePlayer : seat)}>
        <span>End turn</span>
      </button>
    );
    const leaveMatch = onLeave && (
      <button type="button" disabled={busy} onClick={onLeave}>
        {finished ? "Leave the table" : online ? "Leave the match" : "Leave, and go on later"}
      </button>
    );
    return (
      <InStyle snap={snap} cards={cards}>
        <div className={`game-table realms${player ? " for-players" : ""}`} style={themeStyle(layout)}>
          <TableFontFace layout={layout} />
          {playAsk && playAsk.instance && view.actions?.play.some((p) => p.instance === playAsk.instance) && <PlayPick ask={playAsk} view={view} act={act} onClose={() => setPlayAsk(null)} />}
          {devBar}
          <FullHeight rootRef={tableRef}>
            {handOver ? (
              <Handover layout={layout} match={table.background}>
                {waiting}
                {onLeave && (
                  <button type="button" className="rt-round" aria-label="Leave the table" title="Leave the table" onClick={onLeave}>
                    ✕
                  </button>
                )}
              </Handover>
            ) : (
              <>
                <DressProvider dresses={dresses}>
                  <RealmsSurface
                    ctx={{ ...ctx, portraits }}
                    backdrop={table.background}
                    onAway={() => setSelected(null)}
                    start={
                      <>
                        <MatchMenu>
                          {leaveMatch}
                          {matchButtons}
                          <hr />
                          {switches}
                          <hr />
                          {tools.bar}
                        </MatchMenu>
                        <strong>{view.mulligan !== undefined ? "Before the first turn" : `Turn ${view.turn}`}</strong>
                      </>
                    }
                    middle={
                      <>
                        <BossBar view={view} nameOf={(p) => table.ai?.find((a) => a.player === p)?.name ?? nameOf(p)} />
                        <StatesBar view={view} />
                      </>
                    }
                    end={
                      <button type="button" className="rt-log-button" aria-expanded={logOpen} onClick={() => setLogOpen(!logOpen)}>
                        {logOpen ? "Hide log" : "Log"}
                      </button>
                    }
                    actions={
                      <>
                        <ComputerStatus table={table} busy={busy} name={nameOf} failed={!!error} onRetry={() => void run(() => conn.aiStep(viewer))} />
                        <StackList view={view} />
                        {passing && !popup ? null : prompts}
                        {view.priority && passing && (
                          <p className="rt-ask" role="region" aria-label="Respond">
                            <strong>{nameOf(view.priority.player)}</strong> may respond to {view.stack.length ? <strong>{view.stack[view.stack.length - 1].ability}</strong> : <>the end of the {view.phase.name} phase</>}
                          </p>
                        )}
                        <div className="rt-turn" role="toolbar" aria-label="Turn">
                          <span className={`rt-whose${yours ? " yours" : ""}`}>{view.mulligan !== undefined ? `${nameOf(view.mulligan)} is deciding whether to mulligan` : yours && !teamActs(view) ? "Your turn" : turnWords(view, nameOf)}</span>
                          {phases}
                          {drawButton}
                          {big === "pass" ? (
                            <button type="button" className="rt-go" data-tutorial-button="pass" disabled={!canPass} onClick={() => act({ type: "pass" }, view.priority!.player)}>
                              <span>Pass</span>
                            </button>
                          ) : big === "end" ? (
                            endButton("rt-go")
                          ) : (
                            nextButton("rt-go")
                          )}
                          {big === "next" && endButton("rt-second")}
                          {handOverButtons}
                        </div>
                      </>
                    }
                    notes={
                      <>
                        {online?.note}
                        {table.error && <Notice kind="error">{table.error}</Notice>}
                        {error && <Notice kind="error">{error}</Notice>}
                        {tools.panel}
                      </>
                    }
                    float={
                      (tutorial || puzzle || selectedCard) && (
                        <>
                          {lessons}
                          {selectedCard && (
                            <div className="rt-card">
                              <button type="button" className="rt-round rt-close" aria-label="Close the card details" onClick={() => setSelected(null)}>
                                ✕
                              </button>
                              <Inspector c={selectedCard} ctx={ctx} act={act} zones={view.zones} />
                            </div>
                          )}
                        </>
                      )
                    }
                    log={
                      logOpen && (
                        <>
                          <MatchLog view={view} talk={table.aiTalk} />
                          {tools.list}
                          {!player && <ComputerStudy table={table} />}
                        </>
                      )
                    }
                  />
                </DressProvider>
                {arrowsAndChoice}
                {finished && !puzzle && popupAside !== resultKey && (
                  <div className={`rt-result ${result.toLowerCase()}`} role="dialog" aria-label="Match over">
                    <div>
                      <h2>{result}</h2>
                      <p>{why.charAt(0).toUpperCase() + why.slice(1)}</p>
                      {afterText && afterText.seed === table.seed && <p aria-label="Match reward">{afterText.text}</p>}
                      {online?.note}
                      <div className="rt-result-buttons">
                        {!tutorial && (
                          <button type="button" className="rt-go" disabled={busy} onClick={() => (onLeave ? onLeave() : void endMatch())}>
                            <span>Continue</span>
                          </button>
                        )}
                        <button type="button" className="rt-second" onClick={() => setPopupAside(resultKey)}>
                          Look at the table
                        </button>
                      </div>
                      {recapRow}
                      <LossReportPanel table={table} />
                    </div>
                  </div>
                )}
              </>
            )}
          </FullHeight>
        </div>
      </InStyle>
    );
  }

  return (
    <div className={`game-table${layout?.theme?.buttonAssetId ? " button-images" : ""}`} style={{ ...themeStyle(layout), ...withBackdrop(layout, table.background) }}>
      <TableFontFace layout={layout} />
      {playAsk && playAsk.instance && view.actions?.play.some((p) => p.instance === playAsk.instance) && <PlayPick ask={playAsk} view={view} act={act} onClose={() => setPlayAsk(null)} />}
      <div className="table-bar" role="toolbar" aria-label="Turn">
        {view.mulligan !== undefined ? (
          <>
            <strong>Before the first turn</strong>
            <span>{nameOf(view.mulligan)} is deciding whether to mulligan</span>
          </>
        ) : (
          <>
            <strong>Turn {view.turn}</strong>
            <span>{turnWords(view, nameOf)}</span>
          </>
        )}
        {phases}
        <span className="spacer" />
        {drawButton}
        <button type="button" data-tutorial-button="nextPhase" disabled={busy || !!finished || !canNext} onClick={() => act({ type: "nextPhase" }, developer ? view.activePlayer : seat)}>
          Next phase
        </button>
        <button type="button" data-tutorial-button="endTurn" disabled={busy || !!finished || !canEnd} onClick={() => act({ type: "endTurn" }, developer ? view.activePlayer : seat)}>
          End turn
        </button>
        {handOverButtons}
        {matchButtons}
        {switches}
        {tools.bar}
      </div>
      {online && onLeave && (
        <div className="row">
          <button type="button" onClick={onLeave}>
            {finished ? "Leave the table" : "Leave the match"}
          </button>
        </div>
      )}
      {online?.note}
      <BossBar view={view} nameOf={(p) => table.ai?.find((a) => a.player === p)?.name ?? nameOf(p)} />
      <StatesBar view={view} />
      {lessons}
      {devBar}
      {finished && !puzzle && (
        <Notice kind="success">
          Match over: {winnersWords(view, finished.winners, nameOf)} ({finished.reason}).
          {afterText && afterText.seed === table.seed && (
            <>
              <br />
              <span aria-label="Match reward">{afterText.text}</span>
            </>
          )}
          {recapRow}
          <LossReportPanel table={table} />
        </Notice>
      )}
      <ComputerStatus table={table} busy={busy} name={nameOf} failed={!!error} onRetry={() => void run(() => conn.aiStep(viewer))} />
      {table.error && !handOver && <Notice kind="error">{table.error}</Notice>}
      {error && <Notice kind="error">{error}</Notice>}

      {tools.panel}
      {handOver ? (
        waiting
      ) : (
        <div ref={tableRef} className={`table-layout${layout?.panel === "left" ? " panel-left" : ""}`}>
            <DressProvider dresses={dresses}>
              <TableSurface ctx={online ? { ...ctx, portraits: faces } : ctx} />
            </DressProvider>
          {arrowsAndChoice}
          {popup && (
            <div className="table-popup" role="dialog" aria-label={finished ? "Match over" : "Respond"}>
              {finished ? (
                <div className="panel stack">
                  <h2>{finished.winners.length ? winnersWords(view, finished.winners, nameOf) : "No winner"}</h2>
                  <p className="muted">{finished.reason}</p>
                  {!online && <RecapButton place="table" />}
                </div>
              ) : (
                prompts
              )}
              <button type="button" className="link small" onClick={() => setPopupAside(popupKey)}>
                {finished ? "Close" : "Show in the side panel instead"}
              </button>
            </div>
          )}
          <aside className="table-panel stack">
            {layout?.mode === "free" && <StackList view={view} />}
            {!popup && prompts}
            {selectedCard ? <Inspector c={selectedCard} ctx={ctx} act={act} zones={view.zones} /> : <p className="muted small panel">Click a card to see it. Drag a card from your hand onto a zone to play it.</p>}
            <ComputerStudy table={table} />
            {tools.list}
            <MatchLog view={view} talk={table.aiTalk} />
          </aside>
        </div>
      )}
    </div>
  );
}
