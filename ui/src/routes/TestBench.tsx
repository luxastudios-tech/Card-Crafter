// The effect test bench: a developer (hotseat) match on the open project's
// rules and cards. Pick a list of cards for each player, start, then act for
// either player, answer target choices, and read the log. Every action goes
// through the same engine commands the game table will use.
import { BossBar } from "../table/boss";
import { StatesBar } from "../table/states";
import { BoardCards, onBoard, SpacePicker, SpaceSelect, tableZones } from "../table/board";
import { FightButtons, fightBadge, FightPanel } from "../table/fight";
import { isPlaced, SecretPanel } from "../table/secret";
import { DecisionOverlay, decisionSeconds } from "../table/DecisionOverlay";
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { termLower } from "../table/terms";
import { Navigate, useLocation, useSearchParams } from "react-router-dom";
import { api, errorMessage } from "../api/client";
import type {
  BoardSpace,
  BenchView,
  BenchTools,
  Card,
  Condition,
  Deck,
  DeckEntry,
  DeckReport,
  EffectWarning,
  HoverZoom,
  MatchCardView,
  MatchCommand,
  MatchView,
  MatchZoneView,
  OptionView,
  Position,
  ReplaySummary,
  SecondaryDeckRule,
  Prints,
  SetupSnapshot,
  Viewer,
} from "../api/types";
import { ConfirmDialog, Notice, PageHeader, Section } from "../components/ui";
import { CardFace } from "../render/CardFace";
import { DeckBadge } from "../decks/DeckBadge";
import { checkAll } from "./DeckBuilder";
import { useApp } from "../state/AppContext";
import { BossFighters, brokenDecks, HandOverButtons, moreSeats, MoreSeats, moreSeatsReady, TeamsLine, turnWords, withBossSeats, withMoreSeats, winnersWords, TeamBadge, type MoreSeat } from "../table/seats";
import { benchConnection } from "../table/connection";
import { HandPickFan, hiddenHandOptions } from "../table/HandPick";
import { RecapButton } from "../table/MatchRecap";
import { RememberedLine } from "../table/waiting";
import { BuyCard } from "../table/market";
import { WatchButton } from "../theater/ReplayTheater";
import { ComputerStatus, ComputerStudy, MatchLog, OpponentPicker, asSeatChoice, opponentDeck, seatsForStart, useComputerTurns, LossReportPanel } from "../table/computer";
import { choiceOpponentId, type OpponentData, type SeatChoice } from "../opponents/model";
import type { SetupItem } from "../api/types";
import { Counters, cardNotes, effectiveHoverZoom, hoverZoomEnabled, setHoverZoomEnabled } from "../table/battle";
import { CardHelpBody, hasCardHelp, useCardHover } from "../table/CardHelp";
import { TableArrows } from "../table/Arrows";
import { useMatchTools } from "../table/MatchPanel";
import type { BenchArrival, TableHelp } from "../table/matchTools";
import { animationsEnabled, setAnimationsEnabled, shownInLog, useTableVisuals } from "../vfx/useTableVisuals";
import { useMusic, useTableSounds } from "../audio/useGameSounds";
import { SoundToggle } from "../audio/SoundSettingsPanel";
import { asksForX, clampX } from "../table/xValue";
import { matchSides } from "../render/back";
import { SaveCardTest } from "../cardtests/SaveCardTest";
import { RecordingBar } from "../tutorials/RecordingBar";
import { bringsDeck, scenarioApi, uniqueName, whenText, type Scenario } from "../scenarios/model";
import { printLook } from "../render/versions";
import { FormatSelect } from "../setup/FormatSelect";
import { decksFor, formatName, liveFormat, snapFor } from "../setup/formats";

interface SavedSetup {
  /** Saved deck ids for Player 1 and Player 2. */
  deckIds: [string, string];
  seed: string;
  firstPlayer: string;
  /** The third player and on, in games for more than two. */
  more?: MoreSeat[];
  /** How many players fight a boss together (missing: as many as the game has). */
  fighters?: number;
  /** Developer testing: start even when a deck breaks the deck rules. */
  allowInvalid: boolean;
  /** The computer plays each seat at this level, or as a creator-made opponent (`opp:<id>`); empty: you do. */
  computer: [SeatChoice, SeatChoice];
  /** Saved secondary deck ids (games with a secondary deck rule); empty: none. */
  secondaryIds: [string, string];
  /** Decisions have the rules' time limit (off: no limit). */
  timer: boolean;
  /** Start from this scenario's board; empty: a fresh deal. */
  scenario: string;
  /** The format to play; empty or missing: the main one. */
  format?: string;
}

const EMPTY_SETUP: SavedSetup = { deckIds: ["", ""], secondaryIds: ["", ""], seed: "", firstPlayer: "", allowInvalid: false, computer: ["", ""], timer: true, scenario: "" };
const storageKey = (projectId: string) => `bench-setup:${projectId}`;

function loadSetup(projectId: string): SavedSetup {
  try {
    const raw = localStorage.getItem(storageKey(projectId));
    if (!raw) return EMPTY_SETUP;
    const s = JSON.parse(raw) as Partial<SavedSetup>;
    const ids = Array.isArray(s.deckIds) && s.deckIds.length === 2 ? (s.deckIds.map((x) => (typeof x === "string" ? x : "")) as [string, string]) : EMPTY_SETUP.deckIds;
    const computer: [SeatChoice, SeatChoice] = Array.isArray(s.computer) ? [asSeatChoice(s.computer[0]), asSeatChoice(s.computer[1])] : ["", ""];
    const second = Array.isArray(s.secondaryIds) && s.secondaryIds.length === 2 ? (s.secondaryIds.map((x) => (typeof x === "string" ? x : "")) as [string, string]) : EMPTY_SETUP.secondaryIds;
    return { deckIds: ids, secondaryIds: second, seed: s.seed ?? "", firstPlayer: s.firstPlayer ?? "", allowInvalid: s.allowInvalid === true, computer, timer: s.timer !== false, scenario: typeof s.scenario === "string" ? s.scenario : "", ...(typeof s.format === "string" && s.format ? { format: s.format } : {}), ...(Array.isArray(s.more) ? { more: s.more } : {}), ...(typeof s.fighters === "number" ? { fighters: s.fighters } : {}) };
  } catch {
    return EMPTY_SETUP;
  }
}

/** One card id per copy, leaving out cards no longer in the project. */
export function expand(entries: DeckEntry[], cards: Card[]): string[] {
  const live = new Set(cards.map((c) => c.id));
  return entries.flatMap((e) => (live.has(e.cardId) ? Array<string>(Math.max(0, e.count)).fill(e.cardId) : []));
}

/** Whether a seat's computer opponent can play a format: not when it always plays a deck built for another. */
export function opponentFits(choice: SeatChoice, format: string, snap: SetupSnapshot, decks: Deck[]): boolean {
  const opp = (snap.aiOpponents as SetupItem<OpponentData>[]).find((o) => o.id === choiceOpponentId(choice));
  const deck = opp?.data.deck?.type === "always" ? decks.find((d) => d.id === (opp.data.deck as { deckId: string }).deckId) : undefined;
  return !deck || (deck.formatId ?? "") === format;
}

export const deckSize = (d: Deck) => d.cards.reduce((n, e) => n + e.count, 0);

/** What the game calls a leader. */
export const leaderLabel = (snap: SetupSnapshot) => snap.rules.deck.leader?.label.trim() || "Leader";

/** The deck's leader card id to start a match with: only when the game has a leader rule and the card still exists. */
export function leaderOf(deck: Deck, cards: Card[], snap: SetupSnapshot): string | null {
  if (!snap.rules.deck.leader || !deck.leaderId) return null;
  return cards.some((c) => c.id === deck.leaderId) ? deck.leaderId : null;
}

export const playerName = (p: number) => `Player ${p + 1}`;

/** What a player sees in an option list. */
export function optionLabel(o: OptionView): string {
  if (o.type === "label") return o.label;
  return o.type === "player" ? playerName(o.player) : o.name ?? `Hidden card #${o.instance}`;
}

// ------------------------------------------------------------------ setup

function Problems({ report }: { report: DeckReport }) {
  return (
    <ul className="plain-list small">
      {report.problems.slice(0, 5).map((p, i) => (
        <li key={i} className="danger-text">
          {p.message}
        </li>
      ))}
      {report.problems.length > 5 && <li className="muted">…and {report.problems.length - 5} more</li>}
    </ul>
  );
}

/** Pick a player's main deck; a main deck paired with a secondary deck picks that one too. */
export function pickDeck<T extends { deckIds: [string, string]; secondaryIds: [string, string] }>(setup: T, i: number, id: string, decks: Deck[]): T {
  const deckIds = (i === 0 ? [id, setup.deckIds[1]] : [setup.deckIds[0], id]) as [string, string];
  const paired = decks.find((d) => d.id === id)?.secondaryId;
  const pairedOk = !!paired && decks.some((d) => d.id === paired && d.kind === "secondary");
  const secondaryIds = pairedOk ? ((i === 0 ? [paired, setup.secondaryIds[1]] : [setup.secondaryIds[0], paired]) as [string, string]) : setup.secondaryIds;
  return { ...setup, deckIds, secondaryIds };
}

/** A player's chosen secondary deck, when the game has a secondary deck rule and the deck still exists. */
export function secondaryOf(id: string | undefined, decks: Deck[], snap: SetupSnapshot): Deck | undefined {
  if (!snap.rules.deck.secondary || !id) return undefined;
  return decks.find((d) => d.id === id && d.kind === "secondary");
}

/** Why a secondary deck can't go with a main deck: it is built for another leader. */
export function secondaryMismatch(primary: Deck | undefined, second: Deck | undefined, snap: SetupSnapshot): string | null {
  const rule = snap.rules.deck.leader;
  if (!rule || !primary || !second?.leaderId || second.leaderId === primary.leaderId) return null;
  return `"${second.name}" is built for another ${rule.label || "leader"} than this deck's.`;
}

/** Whether the secondary deck choices can start a match: a required rule needs one for each player, and each must fit its main deck's leader. */
export function secondaryReady(ids: [string, string], decks: Deck[], snap: SetupSnapshot, primaryIds?: [string, string]): boolean {
  const rule = snap.rules.deck.secondary;
  if (rule?.required && !ids.every((id) => !!secondaryOf(id, decks, snap))) return false;
  return !primaryIds || primaryIds.every((p, i) => !secondaryMismatch(decks.find((d) => d.id === p), secondaryOf(ids[i], decks, snap), snap));
}

/** Secondary decks to start a match with (empty when nobody brings one). */
export function secondaryCards(ids: [string, string], decks: Deck[], cards: Card[], snap: SetupSnapshot): string[][] {
  const out = ids.map((id) => {
    const d = secondaryOf(id, decks, snap);
    return d ? expand(d.cards, cards) : [];
  });
  return out.some((x) => x.length > 0) ? out : [];
}

export function DeckChoice({
  index,
  decks,
  reports,
  value,
  onChange,
  cards,
  editLink = true,
  secondary,
}: {
  index: number;
  decks: Deck[];
  reports: Record<string, DeckReport>;
  value: string;
  onChange: (id: string) => void;
  cards?: Map<string, Card>;
  editLink?: boolean;
  /** Games with a secondary deck rule: the rule and the chosen secondary deck. */
  secondary?: { rule: SecondaryDeckRule; value: string; onChange: (id: string) => void; snap: SetupSnapshot };
}) {
  const snapForMismatch = secondary?.snap;
  const rule = secondary?.rule;
  const primaries = rule ? decks.filter((d) => d.kind !== "secondary") : decks;
  const deck = primaries.find((d) => d.id === value);
  const report = deck ? reports[deck.id] : undefined;
  const second = rule ? decks.find((d) => d.kind === "secondary" && d.id === secondary.value) : undefined;
  const secondReport = second ? reports[second.id] : undefined;
  return (
    <div className="panel bench-deck" aria-label={`${playerName(index)} setup`}>
      <h3>{playerName(index)}</h3>
      <label>
        {rule ? `${rule.primaryLabel || "Primary"} deck` : "Deck"}
        <select aria-label={`${playerName(index)} deck`} value={deck ? deck.id : ""} onChange={(e) => onChange(e.target.value)}>
          <option value="">Choose a deck…</option>
          {primaries.map((d) => (
            <option key={d.id} value={d.id}>
              {d.name} ({deckSize(d)} cards){reports[d.id] && !reports[d.id].valid ? " – breaks the rules" : ""}
            </option>
          ))}
        </select>
      </label>
      {deck && (
        <p className="small">
          {deckSize(deck)} cards <DeckBadge report={report} />
          {editLink && (
            <>
              {" "}
              · <a href={`#/decks/${deck.id}`}>Edit in Deck Builder</a>
            </>
          )}
        </p>
      )}
      {deck && report?.leader && (
        <p className="small" aria-label={`${playerName(index)} ${report.leader.label}`}>
          {report.leader.label}: {report.leader.cardId ? cards?.get(report.leader.cardId)?.name ?? "a deleted card" : <span className="danger-text">none chosen</span>}
        </p>
      )}
      {deck?.description && <p className="muted small">{deck.description}</p>}
      {report && !report.valid && <Problems report={report} />}
      {rule && secondary && (
        <>
          <label>
            {rule.label || "Secondary"} deck
            <select aria-label={`${playerName(index)} ${rule.label || "secondary"} deck`} value={second ? second.id : ""} onChange={(e) => secondary.onChange(e.target.value)}>
              <option value="">{rule.required ? "Choose a deck…" : "None"}</option>
              {decks
                .filter((d) => d.kind === "secondary")
                .map((d) => (
                  <option key={d.id} value={d.id}>
                    {d.name} ({deckSize(d)} cards){reports[d.id] && !reports[d.id].valid ? " – breaks the rules" : ""}
                  </option>
                ))}
            </select>
          </label>
          {second && (
            <p className="small">
              {deckSize(second)} cards <DeckBadge report={secondReport} />
            </p>
          )}
          {secondReport && !secondReport.valid && <Problems report={secondReport} />}
          {!second && rule.required && <p className="small danger-text">This game needs a {rule.label || "secondary"} deck.</p>}
          {snapForMismatch && secondaryMismatch(deck, second, snapForMismatch) && <p className="small danger-text">{secondaryMismatch(deck, second, snapForMismatch)}</p>}
        </>
      )}
    </div>
  );
}

// ------------------------------------------------------------------ match

export interface Ctx {
  snap: SetupSnapshot;
  cards: Map<string, Card>;
  view: MatchView;
  seat: number;
  selected: number | null;
  choosing: Set<number> | null;
  onSelect: (c: MatchCardView) => void;
  /** Enlarge on hover as it is in effect (see `effectiveHoverZoom`); missing: off. */
  hoverZoom?: HoverZoom;
  /** Help the viewer turned on (see `table/MatchTools`); missing: none. */
  help?: TableHelp;
  /** Cards that can be played or used now, to highlight. */
  playable?: Set<number>;
  /** Abilities that can be used now, as `card:ability`. */
  usable?: Set<string>;
  /** Cards the coach's suggestion is about. */
  coached?: Set<number>;
}

/** A card's name, or how a face-down card the viewer may not see is called. */
export function cardName(c: MatchCardView): string {
  return c.hidden ? "Face-down card" : c.name;
}

/** A seat's foils and card versions, from its decks (looks only). */
export function deckLooks(main: Deck | undefined, secondary: Deck | null | undefined): { prints?: Prints; secondaryPrints?: Prints } {
  const has = (d: Deck | null | undefined) => !!d?.prints && Object.keys(d.prints).length > 0;
  return { ...(has(main) ? { prints: main!.prints } : {}), ...(has(secondary) ? { secondaryPrints: secondary!.prints } : {}) };
}

export function CardTile({ c, ctx, role }: { c: MatchCardView; ctx: Ctx; role?: string }) {
  const sides = c.hidden ? null : matchSides(c.cardId, ctx.cards, ctx.snap);
  const printed = sides?.face;
  const backArt = !!(c.flipped && sides?.back?.smallView === "cardBack");
  const look = printed ? printLook({ ...printed, name: c.name, values: c.values }, c.print, ctx.snap.rules.packs?.foils ?? [], printed) : null;
  const face = look?.card ?? null;
  const choosable = ctx.choosing !== null && ctx.view.choice?.options.some((o) => o.type === "card" && o.instance === c.instance);
  const picked = ctx.choosing?.has(c.instance);
  const canAct = !!ctx.playable?.has(c.instance);
  const cls = ["bench-card", ctx.selected === c.instance ? "selected" : "", choosable ? "choosable" : "", picked ? "picked" : "", canAct ? "can-act" : "", ctx.coached?.has(c.instance) ? "coached" : "", c.tapped ? "tapped" : ""].join(" ");
  const name = cardName(c);
  const zoom = useCardHover({ c, card: face, other: sides?.other, snap: ctx.snap, zoom: ctx.hoverZoom, enlarge: !!ctx.hoverZoom?.allZones || role === "hand", explain: !!ctx.help?.explain, name });
  return (
    <li>
      <button
        type="button"
        className={cls}
        data-instance={c.instance}
        aria-label={`${name} (#${c.instance})`}
        aria-description={cardNotes(c, canAct)}
        aria-pressed={ctx.selected === c.instance}
        onClick={() => ctx.onSelect(c)}
        onMouseEnter={(e) => zoom.enter(e.currentTarget)}
        onMouseLeave={zoom.leave}
        onMouseDown={zoom.leave}
      >
        {c.hidden ? (
          <span className="bench-card-text bench-card-back">Face down</span>
        ) : backArt ? (
          <span className="bench-card-text bench-card-back">Back side</span>
        ) : face ? (
          <CardFace card={face} snap={ctx.snap} foil={look?.foil} fallback={<span className="bench-card-text">{name}</span>} />
        ) : (
          <span className="bench-card-text">{name}</span>
        )}
        <Counters counters={c.counters} over />
        <span className="bench-card-caption small">
          {name}
          {c.leader && <span className="badge good">{leaderLabel(ctx.snap)}</span>}
          {c.flipped && <span className="badge">flipped</span>}
          {c.tapped && <span className="badge">{termLower(ctx.view.terms, "tapped")}</span>}
          {c.faceDown && !c.hidden && <span className="badge">{termLower(ctx.view.terms, "faceDown")}</span>}
          {c.controller !== c.owner && <span className="badge">P{c.controller + 1}</span>}
          {c.changed.length > 0 && (
            <span className="badge warning" title={`Changed: ${c.changed.join(", ")}`}>
              changed
            </span>
          )}
          {c.attachedTo !== null && <span className="badge">on #{c.attachedTo}</span>}
          {c.token && <span className="badge">token</span>}
          {fightBadge(ctx.view, c.instance) && <span className="badge warning">{fightBadge(ctx.view, c.instance)}</span>}
          {isPlaced(ctx.view, c.instance) && <span className="badge good">placed</span>}
        </span>
      </button>
      {zoom.drawn}
    </li>
  );
}

function ZoneBox({ z, ctx, act }: { z: MatchZoneView; ctx: Ctx; act: (cmd: MatchCommand, player?: number) => void }) {
  const owner = z.owner;
  return (
    <section className={`bench-zone role-${z.role}`} aria-label={`${z.name}${owner === null ? "" : ` of ${playerName(owner)}`}`}>
      <div className="row wrap bench-zone-head">
        <strong>{z.name}</strong>
        <span className="muted small">
          {z.count} {z.count === 1 ? "card" : "cards"}
          {z.visibility !== "public" ? ` · ${z.visibility === "owner" ? "owner only" : "hidden"}` : ""}
        </span>
        <span className="spacer" />
        {z.role === "deck" && owner !== null && ctx.view.draw?.mode === "manual" && owner === ctx.view.activePlayer && (
          <button type="button" className="small primary" disabled={!ctx.view.draw.left} onClick={() => act({ type: "drawCard" }, owner)} title={`Draw for the turn (limit ${ctx.view.draw.limit})`}>
            Draw ({ctx.view.draw.left} left)
          </button>
        )}
        {z.role === "deck" && owner !== null && ctx.view.developerMode && (
          <>
            <button type="button" className="small" onClick={() => act({ type: "draw", player: owner, count: 1 })} title="Developer tool: draws a card, ignoring the draw limit">
              Draw extra
            </button>
            <button type="button" className="small" onClick={() => act({ type: "shuffle", zone: z.zone, owner })}>
              Shuffle
            </button>
          </>
        )}
      </div>
      {z.cards === null ? (
        <div className="bench-backs" aria-label={`${z.count} face-down cards`}>
          {Array.from({ length: Math.min(z.count, 5) }, (_, i) => (
            <span key={i} className="bench-back" />
          ))}
        </div>
      ) : onBoard(ctx.view, z) ? (
        <BoardCards view={ctx.view} z={z} seat={0} playerName={playerName} renderCard={(c) => <CardTile key={c.instance} c={c} ctx={ctx} role={z.role} />} />
      ) : z.cards.length === 0 && z.count === 0 ? (
        <p className="muted small">Empty</p>
      ) : (
        <ul className={`bench-cards${z.role === "deck" ? " deck" : ""}`}>
          {(z.role === "deck" ? z.cards.slice(0, 1) : z.cards).map((c) => (
            <CardTile key={c.instance} c={c} ctx={ctx} role={z.role} />
          ))}
          {z.role === "deck" && z.cards.length > 1 && <li className="muted small">top card of {z.cards.length}</li>}
          {z.cards.length < z.count && <li className="muted small">{z.count - z.cards.length} hidden</li>}
        </ul>
      )}
    </section>
  );
}

/** Whether a summoning condition gives up cards as materials anywhere inside it. */
function hasMaterials(c: Condition | undefined): boolean {
  if (!c) return false;
  if (c.type === "materials") return true;
  if (c.type === "all" || c.type === "any") return c.conditions.some(hasMaterials);
  if (c.type === "not") return hasMaterials(c.condition);
  return false;
}

export function Inspector({ c, ctx, act, zones }: { c: MatchCardView; ctx: Ctx; act: (cmd: MatchCommand, player?: number) => void; zones: MatchZoneView[] }) {
  const { snap, view } = ctx;
  const unexplained = c.changed.filter((k) => !c.explain?.some((e) => e.field === k));
  const zone = zones.find((z) => z.cards?.some((x) => x.instance === c.instance));
  // A hidden card says nothing about its other side.
  const sides = c.hidden ? null : matchSides(c.cardId, ctx.cards, snap);
  const printed = sides?.face;
  const other = sides?.other;
  // Looking at the side that faces down; the card itself does not flip.
  const [turned, setTurned] = useState(false);
  const ty = snap.cardTypes.find((t) => t.id === c.cardTypeId);
  const playZones = snap.rules.zones.filter((z) => (ty?.data.restrictions.playZones.length ? ty.data.restrictions.playZones.includes(z.id) : z.role === "play"));
  const [playZone, setPlayZone] = useState("");
  const [onto, setOnto] = useState("");
  const [space, setSpace] = useState<BoardSpace | null>(null);
  const [payment, setPayment] = useState<number[]>([]);
  const [xPick, setXPick] = useState<number | null>(null);
  const [materials, setMaterials] = useState<number[]>([]);
  const [moveZone, setMoveZone] = useState("");
  const [moveOwner, setMoveOwner] = useState(String(c.owner));
  const [position, setPosition] = useState<Position>("top");
  const [field, setField] = useState("");
  const [value, setValue] = useState("");
  useEffect(() => setTurned(false), [c.instance, c.cardId]);
  useEffect(() => {
    setPlayZone("");
    setOnto("");
    setSpace(null);
    setPayment([]);
    setXPick(null);
    setMaterials([]);
    setMoveZone("");
    setMoveOwner(String(c.owner));
    setField("");
    setValue("");
  }, [c.instance, c.owner]);
  const controllerCards = zones.filter((z) => z.role !== "deck").flatMap((z) => (z.cards ?? []).filter((x) => x.controller === c.controller && x.instance !== c.instance));
  const inPlay = zones.filter((z) => z.role === "play").flatMap((z) => z.cards ?? []);
  // Cards in a hand, and cards the rules let be played from where they are
  // (a leader in its starting zone).
  const inHand = zone?.role === "hand" || (view.playableOutsideHand ?? []).includes(c.instance) || !!view.actions?.play.some((p) => p.instance === c.instance);
  const numberFields = (ty?.data.fields ?? []).filter((f) => ["text", "longText", "number", "boolean", "choice"].includes(f.kind));
  const moveTarget = snap.rules.zones.find((z) => z.id === moveZone);
  // Face up, face down or the player's choice: the card type and keywords decide.
  const face = view.actions?.play.find((p) => p.instance === c.instance)?.face ?? c.playFace ?? "up";
  // A player's own view lists the cards they may reveal; the developer view allows any of theirs in play.
  const canReveal = c.faceDown && !c.hidden && (view.actions ? (view.actions.reveal ?? []).includes(c.instance) : view.reveal !== false && zone?.role === "play");

  // X: the range the player can pay now (their own view), else any X for the developer view.
  const xRange = view.actions?.play.find((p) => p.instance === c.instance)?.x;
  const asksX = !!xRange || (!view.actions && asksForX(printed?.values, ty?.data));
  const playX = asksX ? clampX(xPick ?? xRange?.max ?? 0, xRange) : null;
  const abilityX = (a: { id: string; xCost?: unknown }) => {
    if (!a.xCost) return null;
    const r = view.actions?.activate.find((u) => u.instance === c.instance && u.ability === a.id)?.x;
    return clampX(xPick ?? r?.max ?? 0, r);
  };

  const usesMaterials = snap.requirements.some((r) => hasMaterials(r.data.condition));
  const picked = materials.length > 0 ? { materials } : {};
  const withX = { ...(playX !== null ? { x: playX } : {}), ...(space && !onto && (!playZone || playZone === view.board?.zone) ? { space } : {}) };
  function play() {
    act({ type: "playCard", instance: c.instance, zone: playZone || null, onto: onto ? Number(onto) : null, payment, ...picked, ...withX }, c.controller);
  }
  function playFaceDown() {
    act({ type: "playCard", instance: c.instance, zone: playZone || null, onto: onto ? Number(onto) : null, payment, faceDown: true, ...picked, ...withX }, c.controller);
  }
  function setVal() {
    if (!field) return;
    const f = ty?.data.fields.find((x) => x.id === field);
    let v: unknown = value;
    if (value.trim() === "") v = null;
    else if (f && (f.kind === "number")) v = Number(value);
    else if (f?.kind === "boolean") v = value === "true";
    act({ type: "setValue", instance: c.instance, field, value: v });
  }

  return (
    <aside className="panel bench-inspector" aria-label="Card details">
      <div className="panel-head">
        <h3>{cardName(c)}</h3>
        <span className="muted small">
          #{c.instance} · {zone?.name ?? "?"} · {c.common ? "belongs to nobody yet" : `owner ${playerName(c.owner)}`}
          {!c.common && c.controller !== c.owner ? ` · controlled by ${playerName(c.controller)}` : ""}
          {c.tapped ? ` · ${termLower(view.terms, "tapped")}` : ""}
          {c.faceDown ? ` · ${termLower(view.terms, "faceDown")}` : ""}
          {c.x !== undefined && c.x !== null ? ` · X = ${c.x}` : ""}
        </span>
      </div>
      {other && turned ? (
        <CardFace card={other} snap={snap} className="bench-inspect-face" fallback={<p className="muted small">{other.name} has no template to draw it with.</p>} />
      ) : (
        printed && <CardFace {...printLook({ ...printed, name: c.name, values: c.values }, c.print, snap.rules.packs?.foils ?? [], printed)} snap={snap} className="bench-inspect-face" />
      )}
      {other && (
        <div className="segmented bench-inspect-sides" role="group" aria-label="Side shown">
          {/* A flipped card has its back side up. */}
          {[false, true].map((back) => (
            <button key={String(back)} type="button" aria-pressed={(turned !== !!c.flipped) === back} onClick={() => setTurned(back !== !!c.flipped)}>
              {back ? "Back" : "Front"}
            </button>
          ))}
        </div>
      )}
      {c.keywords.length > 0 && (
        <p className="small">
          Keywords:{" "}
          {c.keywords.map((k) => (
            <span key={k.id} className="badge">
              {k.name}
              {Object.values(k.values).length ? ` ${Object.values(k.values).join(", ")}` : ""}
            </span>
          ))}
        </p>
      )}
      {hasCardHelp(c) && (
        <details open className="card-help-list">
          <summary className="small">What its keywords and numbers mean</summary>
          <CardHelpBody c={c} snap={snap} />
        </details>
      )}
      {unexplained.length > 0 && (
        <p className="small">
          Changed this match:{" "}
          {unexplained.map((k) => (
            <span key={k} className="mono">
              {(ty?.data.fields.find((f) => f.id === k)?.label ?? k) + " " + JSON.stringify(c.values[k] ?? null) + "  "}
            </span>
          ))}
        </p>
      )}
      {Object.keys(c.counters).length > 0 && (
        <div className="row wrap small">
          Counters: <Counters counters={c.counters} />
        </div>
      )}

      <RememberedLine card={c} />
      <BuyCard card={c} view={view} snap={snap} act={act} />

      {inHand && (
        <div className="stack tight">
          <h4>Play as {playerName(c.controller)}</h4>
          <div className="row wrap">
            {asksX && (
              <label title="X: how much to pay or put into this card">
                X
                <input type="number" className="narrow" aria-label="X" min={xRange?.min ?? 0} max={xRange?.max ?? 99} value={playX ?? 0} onChange={(e) => setXPick(Number(e.target.value))} />
                {xRange && <small className="muted"> {xRange.min} to {xRange.max}</small>}
              </label>
            )}
            <label>
              To
              <select aria-label="Play to zone" value={playZone} onChange={(e) => setPlayZone(e.target.value)}>
                <option value="">Default</option>
                {playZones.map((z) => (
                  <option key={z.id} value={z.id}>
                    {z.name}
                  </option>
                ))}
              </select>
            </label>
            {(!playZone || playZone === view.board?.zone) && !onto && <SpaceSelect view={view} card={c} value={space} onChange={setSpace} />}
            {inPlay.length > 0 && (
              <label>
                On top of
                <select aria-label="Play on top of" value={onto} onChange={(e) => setOnto(e.target.value)}>
                  <option value="">Nothing</option>
                  {inPlay.map((x) => (
                    <option key={x.instance} value={x.instance}>
                      {cardName(x)} (#{x.instance})
                    </option>
                  ))}
                </select>
              </label>
            )}
          </div>
          {usesMaterials && controllerCards.length > 0 && (
            <details>
              <summary className="small">Materials ({materials.length} picked)</summary>
              <p className="muted small">Cards to give up for summoning requirements that use materials. Leave empty to let the match pick the first matching ones.</p>
              <ul className="plain-list small">
                {controllerCards.map((x) => (
                  <li key={x.instance}>
                    <label className="check">
                      <input
                        type="checkbox"
                        aria-label={`Use ${cardName(x)} (#${x.instance}) as a material`}
                        checked={materials.includes(x.instance)}
                        onChange={(e) => setMaterials(e.target.checked ? [...materials, x.instance] : materials.filter((p) => p !== x.instance))}
                      />
                      {cardName(x)} (#{x.instance})
                    </label>
                  </li>
                ))}
              </ul>
            </details>
          )}
          {controllerCards.length > 0 && (
            <details>
              <summary className="small">Pay with cards ({payment.length} picked)</summary>
              <p className="muted small">Only needed when element costs are paid by giving up or using cards. Leave empty to let the match pick.</p>
              <ul className="plain-list small">
                {controllerCards.map((x) => (
                  <li key={x.instance}>
                    <label className="check">
                      <input
                        type="checkbox"
                        checked={payment.includes(x.instance)}
                        onChange={(e) => setPayment(e.target.checked ? [...payment, x.instance] : payment.filter((p) => p !== x.instance))}
                      />
                      {cardName(x)} (#{x.instance})
                    </label>
                  </li>
                ))}
              </ul>
            </details>
          )}
          <div className="row wrap">
            {face !== "down" && (
              <button type="button" className="primary" onClick={play}>
                {face === "choice" ? "Play face up" : "Play"}
              </button>
            )}
            {face !== "up" && (
              <button type="button" className={face === "down" ? "primary" : undefined} onClick={playFaceDown}>
                Play face down
              </button>
            )}
            <button type="button" onClick={() => act({ type: "discard", instance: c.instance }, c.controller)}>
              Discard
            </button>
          </div>
        </div>
      )}

      <FightButtons card={c} view={view} act={act} />

      {canReveal && (
        <div className="row wrap">
          <button type="button" className="primary" onClick={() => act({ type: "reveal", instance: c.instance }, c.controller)} title="Turn this card face up for everyone to see">
            Reveal
          </button>
          <span className="muted small">Turns it face up, which sets off its &quot;turned face up&quot; abilities.</span>
        </div>
      )}
      {c.faceDown && !c.hidden && c.activated.some((a) => a.fromFaceDown) && <p className="muted small">Abilities marked &quot;from face down&quot; can be used while it is face down; using one turns it face up.</p>}

      {c.activated.length > 0 && (
        <div className="stack tight">
          <h4>Abilities</h4>
          {c.activated.some((a) => a.xCost) && (
            <label title="X for abilities that cost X">
              X
              <input type="number" className="narrow" aria-label="X for abilities" min={0} max={99} value={xPick ?? abilityX(c.activated.find((a) => a.xCost)!) ?? 0} onChange={(e) => setXPick(Number(e.target.value))} />
            </label>
          )}
          <div className="row wrap">
            {c.activated.map((a) => (
              <button
                key={a.id}
                type="button"
                className={ctx.usable?.has(`${c.instance}:${a.id}`) ? "can-use" : undefined}
                disabled={!!a.onlyIn || (a.oncePerTurn && a.usedThisTurn)}
                title={a.onlyIn ? `Only while the card is in ${a.onlyIn}` : a.oncePerTurn ? (a.usedThisTurn ? "Already used this turn" : "Once per turn") : undefined}
                onClick={() => act({ type: "activate", instance: c.instance, ability: a.id, payment, ...(abilityX(a) !== null ? { x: abilityX(a) } : {}) }, c.controller)}
              >
                {a.name}
                {a.speed === "response" ? " (response)" : ""}
                {c.faceDown && a.fromFaceDown ? " (from face down)" : ""}
              </button>
            ))}
          </div>
        </div>
      )}

      {view.developerMode && (
        <details>
          <summary>Developer tools</summary>
          <div className="stack tight">
            <div className="row wrap">
              <button type="button" onClick={() => act({ type: "setCardState", instance: c.instance, state: "tapped", value: !c.tapped })}>
                {c.tapped ? "Untap" : "Tap"}
              </button>
              <button type="button" onClick={() => act({ type: "setCardState", instance: c.instance, state: "faceDown", value: !c.faceDown })}>
                {c.faceDown ? "Turn face up" : "Turn face down"}
              </button>
              {c.canFlip && (
                <button type="button" onClick={() => act({ type: "setCardState", instance: c.instance, state: "flipped", value: !c.flipped })}>
                  {c.flipped ? "Flip to the front" : "Flip to the back side"}
                </button>
              )}
            </div>
            <div className="row wrap">
              <label>
                Move to
                <select aria-label="Move to zone" value={moveZone} onChange={(e) => setMoveZone(e.target.value)}>
                  <option value="">Choose a zone</option>
                  {snap.rules.zones.map((z) => (
                    <option key={z.id} value={z.id}>
                      {z.name}
                    </option>
                  ))}
                </select>
              </label>
              {moveTarget && !moveTarget.shared && (
                <label>
                  Of
                  <select aria-label="Move to player" value={moveOwner} onChange={(e) => setMoveOwner(e.target.value)}>
                    {view.players.map((p) => (
                      <option key={p.index} value={p.index}>
                        {playerName(p.index)}
                      </option>
                    ))}
                  </select>
                </label>
              )}
              {moveTarget?.ordered && (
                <label>
                  Where
                  <select aria-label="Position" value={position} onChange={(e) => setPosition(e.target.value as Position)}>
                    <option value="top">Top</option>
                    <option value="bottom">Bottom</option>
                    <option value="random">Random</option>
                  </select>
                </label>
              )}
              <button
                type="button"
                disabled={!moveTarget}
                onClick={() => moveTarget && act({ type: "moveCard", instance: c.instance, zone: moveTarget.id, owner: moveTarget.shared ? null : Number(moveOwner), position })}
              >
                Move
              </button>
            </div>
            {numberFields.length > 0 && (
              <div className="row wrap">
                <label>
                  Set
                  <select aria-label="Field to set" value={field} onChange={(e) => setField(e.target.value)}>
                    <option value="">Choose a field</option>
                    {numberFields.map((f) => (
                      <option key={f.id} value={f.id}>
                        {f.label}
                      </option>
                    ))}
                  </select>
                </label>
                <label>
                  To
                  <input aria-label="New value" placeholder="empty restores the printed value" value={value} onChange={(e) => setValue(e.target.value)} />
                </label>
                <button type="button" disabled={!field} onClick={setVal}>
                  Set
                </button>
              </div>
            )}
          </div>
        </details>
      )}
    </aside>
  );
}

export function ChoicePanel({ view, picked, setPicked, act, cardBack, noTable }: { /** There is no table to click cards on. */ noTable?: boolean; view: MatchView; picked: Set<number>; setPicked: (s: Set<number>) => void; act: (cmd: MatchCommand, player?: number) => void; cardBack?: ReactNode }) {
  const choice = view.choice!;
  const keyOf = (o: OptionView) => (o.type === "card" ? o.instance : o.type === "player" ? -1 - o.player : -1000 - o.index);
  if (choice.spaces?.length && view.board)
    return (
      <div className="panel bench-choice" role="region" aria-label="Choice">
        <strong>
          {playerName(choice.player)}: {choice.prompt}
        </strong>
        <SpacePicker view={view} choice={choice} playerName={playerName} onPick={(i) => act({ type: "choose", options: [i] }, choice.player)} />
      </div>
    );
  const labels = choice.options.length > 0 && choice.options.every((o) => o.type === "label");
  if (labels) {
    // "You may" and "choose one": one click answers.
    return (
      <div className="panel bench-choice" role="region" aria-label="Choice">
        <strong>
          {playerName(choice.player)}: {choice.prompt}
        </strong>
        <div className="row wrap">
          {choice.options.map((o, i) => (
            <button key={keyOf(o)} type="button" className={i === 0 ? "primary" : undefined} onClick={() => act({ type: "choose", options: [i] }, choice.player)}>
              {optionLabel(o)}
            </button>
          ))}
        </div>
      </div>
    );
  }
  const chosen = choice.options.map((o, i) => (picked.has(keyOf(o)) ? i : -1)).filter((i) => i >= 0);
  const toggle = (o: OptionView) => {
    const next = new Set(picked);
    const k = keyOf(o);
    if (next.has(k)) next.delete(k);
    else {
      if (choice.max === 1) next.clear();
      next.add(k);
    }
    setPicked(next);
  };
  const ok = chosen.length >= choice.min && chosen.length <= choice.max;
  const confirm = () => act({ type: "choose", options: chosen }, choice.player);
  // Cards from another player's hand: shown fanned out face down to pick from.
  const fan = hiddenHandOptions(view);
  const fanned = new Set(fan.map((o) => o.instance));
  const listed = choice.options.filter((o) => !(o.type === "card" && fanned.has(o.instance)));
  return (
    <div className="panel bench-choice" role="region" aria-label="Choice">
      {fan.length > 0 && (
        <HandPickFan view={view} options={fan} picked={picked} onToggle={toggle} onConfirm={confirm} canConfirm={ok} cardBack={cardBack} ownerName={(p) => view.players[p]?.name || playerName(p)} />
      )}
      <strong>
        {playerName(choice.player)}: {choice.prompt}
      </strong>
      <span className="muted small">
        Pick {choice.min === choice.max ? choice.min : `${choice.min} to ${choice.max}`}.{!noTable && " You can also click cards on the table."}
      </span>
      {choice.options.length === 0 ? (
        <p className="muted small">Only {playerName(choice.player)} can see the options. Switch to their view.</p>
      ) : (
        <div className="row wrap">
          {fan.length > 0 && <span className="small">{fan.length === choice.options.length ? "Pick from the cards in the middle of the screen." : `Or pick from the ${fan.length} cards in the middle of the screen.`} {picked.size > 0 && `${chosen.length} picked.`}</span>}
          {listed.map((o) => (
            <label key={keyOf(o)} className="check">
              <input type={choice.max === 1 ? "radio" : "checkbox"} name="bench-choice" checked={picked.has(keyOf(o))} onChange={() => toggle(o)} />
              {optionLabel(o)}
              {o.type === "card" && <span className="muted small"> #{o.instance}</span>}
            </label>
          ))}
        </div>
      )}
      <div className="row">
        <button type="button" className="primary" disabled={!ok} onClick={confirm}>
          Confirm
        </button>
        {choice.min === 0 && (
          <button type="button" onClick={() => act({ type: "choose", options: [] }, choice.player)}>
            Choose none
          </button>
        )}
      </div>
    </div>
  );
}

function PlayerPanel({ p, view, act, children }: { p: MatchView["players"][number]; view: MatchView; act: (cmd: MatchCommand, player?: number) => void; children: ReactNode }) {
  const amount = (label: string, value: number, onAdjust: (n: number) => void) => (
    <span className="bench-amount" key={label}>
      {label} <strong aria-label={`${label} of ${playerName(p.index)}`}>{value}</strong>
      {view.developerMode && (
        <>
          <button type="button" className="small" aria-label={`Lower ${label} of ${playerName(p.index)}`} onClick={() => onAdjust(-1)}>
            −
          </button>
          <button type="button" className="small" aria-label={`Raise ${label} of ${playerName(p.index)}`} onClick={() => onAdjust(1)}>
            +
          </button>
        </>
      )}
    </span>
  );
  return (
    <section className={`panel bench-player${view.activePlayer === p.index ? " active" : ""}`} aria-label={playerName(p.index)} data-player={p.index}>
      <div className="row wrap">
        <h3>
          {playerName(p.index)}
          <TeamBadge view={view} player={p.index} />
          {view.activePlayer === p.index && <span className="badge good">their turn</span>}
          {p.outcome && <span className={`badge ${p.outcome.type === "won" ? "good" : "bad"}`}>{p.outcome.type === "won" ? "won" : "lost"}</span>}
        </h3>
        {p.resources.map((r) => amount(r.name, r.value, (n) => act({ type: "adjustResource", player: p.index, resource: r.id, amount: n })))}
        {p.pools
          .filter((x) => x.value !== 0 || view.developerMode)
          .map((x) => amount(`${x.name} pool`, x.value, (n) => act({ type: "adjustPool", player: p.index, element: x.id, amount: n })))}
      </div>
      <div className="bench-zones">{children}</div>
    </section>
  );
}

// ------------------------------------------------------------------ history

const COMMAND_WORDS: Record<string, string> = {
  nextPhase: "Next phase",
  endTurn: "End turn",
  playCard: "Play a card",
  activate: "Use an ability",
  pass: "Pass",
  drawCard: "Draw",
  reveal: "Reveal",
  buy: "Buy a card",
  choose: "Choose",
  timeOut: "Ran out of time",
  discard: "Discard",
  concede: "Concede",
  draw: "Draw (developer)",
  moveCard: "Move a card",
  shuffle: "Shuffle",
  adjustResource: "Change a resource",
  adjustPool: "Change a pool",
  setState: "Change a match state",
  setValue: "Set a value",
};

const PREFERRED_LINE: Record<string, string> = { endTurn: "turnEnded", nextPhase: "phaseStarted", playCard: "cardPlayed" };
const ROUTINE_LINES = new Set(["phaseStarted", "turnStarted", "resourceChanged", "poolChanged"]);

/** A step of the history in words: what was done, and its first log line when the view has it. */
export function stepLabel(tools: BenchTools, index: number, view: MatchView): { action: string; detail: string | null } {
  const h = tools.history[index];
  const from = index === 0 ? tools.startLog : tools.history[index - 1].logEnd;
  const lines = view.log.filter((l) => l.seq > from && l.seq <= h.logEnd && shownInLog(l));
  // The line that says best what the action did: the one it is about, else
  // the first that is not routine turn bookkeeping.
  const wanted = PREFERRED_LINE[h.kind];
  const line = (wanted && lines.find((l) => l.event?.type === wanted)) || lines.find((l) => !ROUTINE_LINES.has(l.event?.type ?? "")) || lines[0];
  return { action: COMMAND_WORDS[h.kind] ?? h.kind, detail: line?.text ?? null };
}

function HistoryPanel({ tools, view, busy, lookAt }: { tools: BenchTools; view: MatchView; busy: boolean; lookAt: (step: number) => void }) {
  const total = tools.history.length;
  const step = tools.step ?? total;
  return (
    <section className="panel" aria-label="History">
      <h3>History</h3>
      {total === 0 ? (
        <p className="muted small">Nothing has been done yet. Each action shows here; step back through them to see the board as it was.</p>
      ) : (
        <>
          <div className="row bench-history-bar">
            <button type="button" aria-label="First step" disabled={busy || step === 0} onClick={() => lookAt(0)}>
              ⏮
            </button>
            <button type="button" aria-label="Step back" disabled={busy || step === 0} onClick={() => lookAt(step - 1)}>
              ◀
            </button>
            <input type="range" className="grow" aria-label="Step" min={0} max={total} value={step} disabled={busy} onChange={(e) => lookAt(Number(e.target.value))} />
            <button type="button" aria-label="Step forward" disabled={busy || step >= total} onClick={() => lookAt(step + 1)}>
              ▶
            </button>
            <button type="button" aria-label="Last step" disabled={busy || step >= total} onClick={() => lookAt(total)}>
              ⏭
            </button>
          </div>
          <p className="small muted">
            Step {step} of {total}
            {tools.step === undefined ? " (now)" : ""}
          </p>
          <ol className="plain-list small bench-history" reversed>
            {[...tools.history.keys()].reverse().map((i) => {
              const { action, detail } = stepLabel(tools, i, view);
              const current = i + 1 === step;
              return (
                <li key={i} className={i + 1 > step ? "muted" : undefined}>
                  <button type="button" className={`link${current ? " current" : ""}`} aria-current={current ? "step" : undefined} disabled={busy} onClick={() => lookAt(i + 1)}>
                    {i + 1}. {playerName(tools.history[i].player)} · {action}
                  </button>
                  {detail && <span className="muted"> · {detail}</span>}
                </li>
              );
            })}
            <li className={step === 0 ? undefined : "muted"}>
              <button type="button" className={`link${step === 0 ? " current" : ""}`} aria-current={step === 0 ? "step" : undefined} disabled={busy} onClick={() => lookAt(0)}>
                Start of the match
              </button>
            </li>
          </ol>
        </>
      )}
    </section>
  );
}

function SavedReplays({ projectId, replays, busy, onOpen, onDelete }: { projectId: string; replays: ReplaySummary[]; busy: boolean; onOpen: (r: ReplaySummary) => void; onDelete: (r: ReplaySummary) => void }) {
  if (replays.length === 0) return null;
  return (
    <Section title="Saved replays">
      <ul className="plain-list bench-replays" aria-label="Saved replays">
        {replays.map((r) => (
          <li key={r.file} className="row wrap">
            <strong className="grow">{r.name}</strong>
            <span className="muted small">
              {r.commands} {r.commands === 1 ? "step" : "steps"}
              {r.notes ? ` · ${r.notes} ${r.notes === 1 ? "note" : "notes"}` : ""} · seed {r.seed} · saved {new Date(r.savedAt).toLocaleString()}
            </span>
            <WatchButton source={{ type: "replay", file: r.file }} projectId={projectId} title={r.name} label="Watch" ariaLabel={`Watch ${r.name}`} disabled={busy} />
            <button type="button" disabled={busy} onClick={() => onOpen(r)} title="Go through it step by step, with your notes, and play on from any step" aria-label={`Open ${r.name} on the bench`}>
              Open on the bench
            </button>
            <button type="button" className="danger" disabled={busy} onClick={() => onDelete(r)} aria-label={`Delete ${r.name}`}>
              Delete
            </button>
          </li>
        ))}
      </ul>
      <p className="muted small">A replay plays on the project as it is now. If cards or rules changed so that a step no longer works, it stops there and says why.</p>
    </Section>
  );
}

// ------------------------------------------------------------------ screen


export function TestBench() {
  const { project } = useApp();
  const projectId = project?.summary.id ?? "";
  const [game, setGame] = useState<SetupSnapshot | null>(null);
  const [cards, setCards] = useState<Card[]>([]);
  const [allDecks, setDecks] = useState<Deck[]>([]);
  const [reports, setReports] = useState<Record<string, DeckReport>>({});
  const [warnings, setWarnings] = useState<EffectWarning[]>([]);
  const [setup, setSetup] = useState<SavedSetup>(EMPTY_SETUP);
  const [bench, setBench] = useState<BenchView | null>(null);
  const [seat, setSeat] = useState(0);
  const [developerView, setDeveloperView] = useState(true);
  const [followTurn, setFollowTurn] = useState(true);
  const [selected, setSelected] = useState<number | null>(null);
  const [picked, setPicked] = useState<Set<number>>(new Set());
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [loaded, setLoaded] = useState(false);
  // Pause the computer players (to look at the board, or act for them).
  const [aiPaused, setAiPaused] = useState(false);
  const [replays, setReplays] = useState<ReplaySummary[]>([]);
  const [deleting, setDeleting] = useState<ReplaySummary | null>(null);
  /** The name being typed for "Save replay", or null when the form is closed. */
  const [scenarioName, setScenarioName] = useState<string | null>(null);
  const [testing, setTesting] = useState(false);
  const [replayName, setReplayName] = useState<string | null>(null);
  const [saved, setSaved] = useState<string | null>(null);

  // The game and the decks as the chosen format has them (a running match keeps its own).
  const format = game ? liveFormat(game.rules, bench ? bench.format : setup.format) : "";
  const snap = useMemo(() => game && snapFor(game, format), [game, format]);
  const decks = useMemo(() => (game ? decksFor(game.rules, allDecks, format) : allDecks), [game, allDecks, format]);

  const viewer: Viewer = developerView ? { type: "developer" } : { type: "player", player: seat };
  // "Watch a match" from AI Opponents: start the saved setup at once, with the thinking panel open.
  const [params, setParams] = useSearchParams();
  const watch = params.get("watch") === "1";
  // A card test or a tester's report was opened here: the step to show, and what to say about it.
  const location = useLocation();
  const arrived = useRef(location.state as BenchArrival | null);
  // "Test it" from Scenarios: start on that board at once, or ask for the decks it leaves open.
  const askedScenario = params.get("scenario");
  const [studyOpen, setStudyOpen] = useState(false);
  const autoStart = useRef<(() => void) | null>(null);
  useEffect(() => {
    if (!(watch || askedScenario) || !loaded || !autoStart.current) return;
    const go = autoStart.current;
    autoStart.current = null;
    setParams({}, { replace: true });
    if (watch) setStudyOpen(true);
    go();
  }, [watch, askedScenario, loaded, snap, setParams]);

  const load = useCallback(async () => {
    if (!projectId) return;
    setError(null);
    try {
      const [s, c, report, running, saved, rs] = await Promise.all([api.getSetup(), api.listCards({}), api.customEffectReport(), benchConnection.view({ type: "developer" }), api.listDecks(), api.listTestReplays().catch(() => [])]);
      setGame(s);
      setReplays(rs);
      setDecks(saved);
      setReports(await checkAll(saved));
      setCards(c);
      setWarnings(report.warnings);
      const stored = loadSetup(projectId);
      if (askedScenario) stored.scenario = askedScenario;
      if (!(s.scenarios as Scenario[]).some((x) => x.id === stored.scenario)) stored.scenario = "";
      setSetup(stored);
      const from = arrived.current;
      if (from) {
        arrived.current = null;
        // Coming back to this screen later should not say it again.
        setParams({}, { replace: true });
      }
      setBench(running && from?.step !== undefined ? await api.testMatchViewAt(from.step, { type: "developer" }) : running);
      if (from?.message) setError(from.message);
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

  const run = useCallback(async (f: () => Promise<BenchView | null>) => {
    setBusy(true);
    setError(null);
    setSaved(null);
    try {
      const v = await f();
      setBench(v);
      setPicked(new Set());
      if (v && selected !== null && !v.view.zones.some((z) => z.cards?.some((c) => c.instance === selected))) setSelected(null);
      if (v && followTurn) setSeat(v.view.choice ? v.view.choice.player : v.view.priority ? v.view.priority.player : (v.view.secret?.picking[0] ?? v.view.activePlayer));
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }, [selected, followTurn]);

  // The view changes with the seat when viewing as a player.
  useEffect(() => {
    if (!bench) return;
    // Switching views quickly sends several requests; only the last one counts,
    // or a slower earlier answer would show the view that was left.
    let current = true;
    void (async () => {
      try {
        const step = bench.tools?.step;
        const v = step !== undefined ? await api.testMatchViewAt(step, viewer) : await benchConnection.view(viewer);
        if (current) setBench(v);
      } catch (e) {
        if (current) setError(errorMessage(e));
      }
    })();
    return () => {
      current = false;
    };
  }, [seat, developerView]);

  const lookingBack = bench?.tools?.step !== undefined;
  const act = (cmd: MatchCommand, player?: number) => {
    if (lookingBack) {
      setError("You are looking back at an earlier step. Go back to now, or continue from here, to act.");
      return;
    }
    void run(() => benchConnection.send(player ?? seat, cmd, viewer));
  };
  const lookAt = (step: number) => run(() => api.testMatchViewAt(step, viewer));
  const matchName = () => {
    const from = (snap?.scenarios as Scenario[] | undefined)?.find((x) => x.id === setup.scenario);
    if (from) return from.name;
    const names = setup.deckIds.map((id) => decks.find((d) => d.id === id)?.name).filter(Boolean);
    return names.length === 2 ? `${names[0]} vs ${names[1]}` : "Test match";
  };
  const tools = useMatchTools({
    place: "bench",
    table: bench,
    viewer,
    busy,
    player: bench?.toAct ?? seat,
    coach: true,
    notes: true,
    noteName: () => `${matchName()}, playtest notes`,
    onView: setBench,
    act,
    onJump: (step) => void lookAt(step),
  });

  useComputerTurns(bench, busy, aiPaused || tools.paused, () => void run(() => benchConnection.aiStep(viewer)));

  const cardMap = useMemo(() => new Map(cards.map((c) => [c.id, c])), [cards]);
  const benchRef = useRef<HTMLDivElement>(null);
  const [animations, setAnimations] = useState(animationsEnabled);
  const [hoverZoomOn, setHoverZoomOn] = useState(hoverZoomEnabled);
  useTableVisuals(benchRef, bench?.view, snap, cardMap, animations);
  useTableSounds(bench?.view, snap, cardMap);
  useMusic(snap?.rules.sound?.battleMusic, !!bench);
  // Ctrl+Z undoes and Ctrl+Y (or Ctrl+Shift+Z) redoes while a match runs,
  // unless the focus is in a text box.
  const keys = useRef<{ undo: () => void; redo: () => void } | null>(null);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!keys.current || !(e.ctrlKey || e.metaKey) || e.altKey) return;
      const t = e.target as HTMLElement | null;
      if (t && (t.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(t.tagName))) return;
      const k = e.key.toLowerCase();
      if (k === "z" && !e.shiftKey) {
        e.preventDefault();
        keys.current.undo();
      } else if (k === "y" || (k === "z" && e.shiftKey)) {
        e.preventDefault();
        keys.current.redo();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  if (!project) return <Navigate to="/projects" replace />;
  if (!loaded || !game || !snap) return <p className="muted">{error ?? "Loading…"}</p>;

  const scenario = (snap.scenarios as Scenario[]).find((x) => x.id === setup.scenario);
  // Players whose deck the scenario brings pick none here.
  const scenarioDecks = (p: number) => !!scenario && bringsDeck(scenario.data, p, snap);
  const brings = [0, 1].map(scenarioDecks);
  const chosen = setup.deckIds.map((id) => decks.find((d) => d.id === id));
  const chosenSecond = setup.secondaryIds.map((id) => secondaryOf(id, decks, snap));
  /** Another format: opponents that always play a deck of the old one step down. */
  const pickFormat = (st: SavedSetup, id: string): SavedSetup => ({ ...st, format: id, computer: st.computer.map((c) => (opponentFits(c, id, snap, allDecks) ? c : "")) as [SeatChoice, SeatChoice] });
  // A boss is fought by one to three players on one team.
  const seated = withBossSeats(snap, setup.computer, setup.fighters);
  const more = moreSeats(setup.more, seated.rules.players, scenarioDecks);
  const invalid = [...chosen, ...chosenSecond].some((d, i) => d && !brings[i % 2] && reports[d.id] && !reports[d.id].valid) || brokenDecks(more, decks, reports, snap).length > 0;
  const canStart = moreSeatsReady(more, decks, snap, !!scenario) && chosen.every((d, i) => brings[i] || (d && deckSize(d) > 0)) && (!!scenario || secondaryReady(setup.secondaryIds, decks, snap, setup.deckIds)) && (!invalid || setup.allowInvalid);
  const start = () =>
    run(async () => {
      // Pick up edits made since the screen opened.
      const [c, report, all, rules] = await Promise.all([api.listCards({}), api.customEffectReport(), api.listDecks(), api.getSetup()]);
      const f = liveFormat(rules.rules, setup.format);
      const s = snapFor(rules, f);
      const saved = decksFor(rules.rules, all, f);
      setCards(c);
      setWarnings(report.warnings);
      setDecks(all);
      const rs = await checkAll(saved);
      setReports(rs);
      const picked = setup.deckIds.map((id, i) => (brings[i] ? undefined : saved.find((d) => d.id === id)));
      if (picked.some((d, i) => !d && !brings[i])) throw new Error("A chosen deck no longer exists. Pick the decks again.");
      const [a, b] = picked;
      setGame(rules);
      if (!scenario && !secondaryReady(setup.secondaryIds, saved, s, setup.deckIds)) throw new Error(`Pick a ${s.rules.deck.secondary?.label || "secondary"} deck for each player that fits their main deck.`);
      const seconds = setup.secondaryIds.map((id) => secondaryOf(id, saved, s)).filter((d): d is Deck => !!d);
      const others = moreSeats(setup.more, withBossSeats(s, setup.computer, setup.fighters).rules.players, scenarioDecks);
      const broken = [...[a, b, ...seconds].filter((d): d is Deck => !!d && !!rs[d.id] && !rs[d.id].valid), ...brokenDecks(others, saved, rs, s)];
      if (broken.length > 0 && !setup.allowInvalid) {
        throw new Error(`${broken.map((d) => `"${d.name}"`).join(" and ")} ${broken.length === 1 ? "breaks" : "break"} the deck rules. Fix it in the Deck Builder, or tick "Allow decks that break the rules".`);
      }
      const seed = setup.seed.trim() ? Number(setup.seed) : null;
      const who = seatsForStart(setup.computer, s.aiOpponents as SetupItem<OpponentData>[]);
      const seats = [a, b].map((d, i) => ({ ...(who.levels[i] ? { ai: who.levels[i]! } : {}), ...deckLooks(d, secondaryOf(setup.secondaryIds[i], saved, s)) }));
      const secondary = secondaryCards(setup.secondaryIds, saved, c, s);
      return benchConnection.start(withMoreSeats({ decks: [a, b].map((d) => (d ? expand(d.cards, c) : [])), leaders: [a, b].map((d) => (d ? leaderOf(d, c, s) : null)), ...(scenario ? { scenario: scenario.id } : {}), ...(secondary.length > 0 ? { secondary } : {}), seed, firstPlayer: setup.firstPlayer === "" || Number(setup.firstPlayer) >= others.length + 2 ? null : Number(setup.firstPlayer), seats: seats.some((x) => Object.keys(x).length > 0) ? seats : [], ...(who.opponents ? { opponents: who.opponents } : {}), ...(f ? { format: f } : {}) }, others, saved, c, s), viewer);
    });
  if (watch) autoStart.current = () => (canStart ? void start() : setError("Pick two decks that follow the deck rules to watch a match."));
  else if (askedScenario)
    autoStart.current = () => {
      if (!scenario) return setError("That scenario no longer exists.");
      saveSetup(setup);
      if (canStart) return void start();
      if (bench) void endMatch();
    };
  const restart = () =>
    run(async () => {
      const [s, c, report] = await Promise.all([api.getSetup(), api.listCards({}), api.customEffectReport()]);
      setGame(s);
      setCards(c);
      setWarnings(report.warnings);
      return benchConnection.restart(viewer);
    });
  const endMatch = () =>
    run(async () => {
      await benchConnection.end();
      setReplays(await api.listTestReplays().catch(() => []));
      return null;
    });
  const history = bench?.tools?.history ?? [];
  const undo = (steps = 1) => run(() => api.testMatchUndo(steps, viewer));
  const redo = () => run(() => api.testMatchRedo(viewer));
  const openReplay = (r: ReplaySummary) => run(() => api.openTestReplay(r.file, viewer));
  const deleteReplay = async (r: ReplaySummary) => {
    setDeleting(null);
    try {
      await api.deleteTestReplay(r.file);
      setReplays(await api.listTestReplays());
    } catch (e) {
      setError(errorMessage(e));
    }
  };
  const saveScenario = async () => {
    if (scenarioName === null || !scenarioName.trim()) return;
    setBusy(true);
    setError(null);
    try {
      const made = await scenarioApi.fromMatch("bench", scenarioName.trim(), bench?.tools?.step ?? null);
      setGame(await api.getSetup());
      setSaved(`Saved the board as “${made.name}”. Find it in Scenarios, or start from it here after New match.`);
      setScenarioName(null);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  const defaultReplayName = () => `${matchName()}, turn ${bench?.view.turn ?? 0}`;
  keys.current =
    bench && !busy
      ? {
          undo: () => {
            if (!lookingBack && history.length > 0) void undo();
          },
          redo: () => {
            if (!lookingBack && (bench.tools?.redo ?? 0) > 0) void redo();
          },
        }
      : null;
  const saveReplay = async () => {
    if (replayName === null || !replayName.trim()) return;
    setBusy(true);
    try {
      await api.saveTestReplay(replayName.trim());
      setSaved(`Saved the replay “${replayName.trim()}”. Watch it from the Test bench setup, after New match.`);
      setReplayName(null);
      setReplays(await api.listTestReplays().catch(() => replays));
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const warningBox = warnings.length > 0 && (
    <Notice kind="warning">
      Some abilities use effects that cannot run, so they will do nothing in a match:
      <ul className="plain-list small">
        {warnings.map((w, i) => (
          <li key={i}>
            <strong>{w.place}</strong>: {w.message} <span className="mono muted">{w.effectId}</span>
          </li>
        ))}
      </ul>
      See <a href="#/effects">Effects</a>.
    </Notice>
  );

  if (!bench) {
    return (
      <div className="stack">
        <PageHeader title="Test bench" subtitle="Play both sides of a match on this project's rules to try out cards and abilities. Nothing here changes the project." />
        {!snap.rulesConfigured && <Notice kind="warning">This project has no game rules yet. Set up zones and phases in <a href="#/setup">Game setup</a> first.</Notice>}
        {snap.problems.length > 0 && (
          <Notice kind="warning">
            Game setup has problems that may stop a match from starting:
            <ul className="plain-list small">
              {snap.problems.slice(0, 5).map((p, i) => (
                <li key={i}>
                  {p.source}: {p.message}
                </li>
              ))}
            </ul>
          </Notice>
        )}
        {warningBox}
        {cards.length === 0 ? (
          <Notice>This project has no cards yet. Make some in <a href="#/cards">Cards</a>.</Notice>
        ) : allDecks.length === 0 && !brings.every(Boolean) ? (
          <Notice>
            This project has no decks yet. Build two in the <a href="#/decks">Deck Builder</a> (it can also add the demo decks).
          </Notice>
        ) : (
          <>
            <div className="row wrap">
              <FormatSelect rules={game.rules} value={format} onChange={(id) => saveSetup(pickFormat(setup, id))} />
            </div>
            {decks.length === 0 && !brings.every(Boolean) && (
              <Notice>
                No deck is built for {formatName(game.rules, format)} yet. Build one in the <a href="#/decks">Deck Builder</a>, or pick another format.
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
                  decks={decks}
                  cards={cardMap}
                  reports={reports}
                  value={setup.deckIds[i]}
                  onChange={(id) => saveSetup(pickDeck(setup, i, id, decks))}
                  secondary={snap.rules.deck.secondary ? { rule: snap.rules.deck.secondary, snap, value: setup.secondaryIds[i], onChange: (id) => saveSetup({ ...setup, secondaryIds: (i === 0 ? [id, setup.secondaryIds[1]] : [setup.secondaryIds[0], id]) as [string, string] }) } : undefined}
                />
              ))}
            </div>
          </>
        )}
        {decks.length > 0 && <MoreSeats snap={snap} decks={decks} cards={cardMap} reports={reports} seats={more} showHidden onChange={(m) => saveSetup({ ...setup, more: m })} />}
        <Section title="Match">
          <TeamsLine snap={seated} />
          <div className="row wrap">
            <label>
              Start from
              <select aria-label="Start from" value={scenario?.id ?? ""} onChange={(e) => saveSetup({ ...setup, scenario: e.target.value })}>
                <option value="">A fresh deal</option>
                {(snap.scenarios as Scenario[]).map((x) => (
                  <option key={x.id} value={x.id}>
                    {x.name}
                  </option>
                ))}
              </select>
            </label>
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
            <label>
              Seed
              <input aria-label="Seed" inputMode="numeric" placeholder="random" value={setup.seed} onChange={(e) => saveSetup({ ...setup, seed: e.target.value.replace(/\D/g, "") })} />
            </label>
            <label className="check">
              <input type="checkbox" checked={setup.allowInvalid} onChange={(e) => saveSetup({ ...setup, allowInvalid: e.target.checked })} />
              Allow decks that break the rules (testing)
            </label>
            {decisionSeconds(snap) > 0 && (
              <label className="check" title="When time runs out, a &quot;you may&quot; is declined, an optional pick is skipped, and anything else is picked at random">
                <input type="checkbox" checked={setup.timer} onChange={(e) => saveSetup({ ...setup, timer: e.target.checked })} />
                Decision timer ({decisionSeconds(snap)} seconds)
              </label>
            )}
            {[0, 1].map((i) => (
              <OpponentPicker
                key={i}
                label={`${playerName(i)} is played by`}
                value={setup.computer[i]}
                opponents={snap.aiOpponents as SetupItem<OpponentData>[]}
                showHidden
                nameOf={(id) => snap.resources.find((r) => r.id === id)?.name ?? snap.elements.find((e) => e.id === id)?.name ?? id}
                deckName={(id) => allDecks.find((d) => d.id === id)?.name}
                onChange={(v, o) => {
                  const computer = (i === 0 ? [v, setup.computer[1]] : [setup.computer[0], v]) as [SeatChoice, SeatChoice];
                  const deck = opponentDeck(o);
                  const its = allDecks.find((d) => d.id === deck);
                  const deckIds = its ? ((i === 0 ? [its.id, setup.deckIds[1]] : [setup.deckIds[0], its.id]) as [string, string]) : setup.deckIds;
                  // An opponent with a deck of its own plays that deck's format.
                  saveSetup({ ...setup, computer, deckIds, ...(its ? { format: its.formatId ?? "" } : {}) });
                }}
              />
            ))}
            <BossFighters snap={snap} choices={setup.computer} value={setup.fighters} onChange={(fighters) => saveSetup({ ...setup, fighters })} />
            <button type="button" className="primary" disabled={busy || !canStart} onClick={() => void start()}>
              Start match
            </button>
          </div>
          {scenario && (
            <p className="small">
              Starts from “{scenario.name}”: {whenText(scenario.data, snap)}. <a href={`#/scenarios/${scenario.id}`}>Open it</a>
            </p>
          )}
          {invalid && !setup.allowInvalid && <p className="small danger-text">A chosen deck breaks the deck rules. Fix it in the Deck Builder, or allow it for testing.</p>}
          <p className="muted small">The same seed and decks always deal the same match. A computer player moves on its own and sees only what that player could; pick it for both seats to watch two computers play.</p>
        </Section>
        <SavedReplays projectId={projectId} replays={replays} busy={busy} onOpen={(r) => void openReplay(r)} onDelete={setDeleting} />
        {error && <Notice kind="error">{error}</Notice>}
        {deleting && (
          <ConfirmDialog
            title="Delete replay"
            message={<>Delete the replay “{deleting.name}”? This cannot be undone.</>}
            confirmLabel="Delete replay"
            danger
            onConfirm={() => void deleteReplay(deleting)}
            onCancel={() => setDeleting(null)}
          />
        )}
      </div>
    );
  }

  const view = bench.view;
  const finished = view.status.type === "finished" ? view.status : null;
  const ctx: Ctx = {
    snap,
    cards: cardMap,
    view,
    seat,
    selected,
    hoverZoom: effectiveHoverZoom(snap.rules.table, hoverZoomOn),
    choosing: view.choice ? picked : null,
    help: tools.help,
    playable: tools.playable,
    usable: tools.usable,
    coached: tools.coached,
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
  const zones = tableZones(view);
  const zonesOf = (owner: number | null) => zones.filter((z) => z.owner === owner);
  const shared = zonesOf(null);
  const order = (zs: MatchZoneView[]) => {
    const rank: Record<string, number> = { play: 0, hand: 1, deck: 2, discard: 3, other: 4 };
    return [...zs].sort((a, b) => rank[a.role] - rank[b.role]);
  };

  return (
    <div className="stack bench">
      <PageHeader
        title="Test bench"
        subtitle={
          <span>
            {view.mulligan !== undefined ? `Before the first turn · ${playerName(view.mulligan)} is deciding whether to mulligan` : `Turn ${view.turn} · ${turnWords(view, playerName)} · ${view.phase.name}`}
            <span className="muted small"> · seed {bench.seed}</span>
          </span>
        }
        actions={
          <div className="row wrap">
            <button type="button" disabled={busy || lookingBack || history.length === 0} title={history.length ? `Undo: ${stepLabel(bench.tools!, history.length - 1, view).action} (Ctrl+Z)` : "Nothing to undo"} onClick={() => void undo()}>
              Undo
            </button>
            <button type="button" disabled={busy || lookingBack || !bench.tools?.redo} title="Play the undone action again (Ctrl+Y)" onClick={() => void redo()}>
              Redo{bench.tools?.redo ? ` (${bench.tools.redo})` : ""}
            </button>
            <button type="button" disabled={busy || lookingBack || !!finished} onClick={() => act({ type: "nextPhase" }, view.activePlayer)}>
              Next phase
            </button>
            <button type="button" disabled={busy || lookingBack || !!finished} onClick={() => act({ type: "endTurn" }, view.activePlayer)}>
              End turn
            </button>
            <HandOverButtons view={view} disabled={busy || lookingBack || !!finished} nameOf={playerName} onHandOver={(p) => act({ type: "handOver", player: p }, view.activePlayer)} />
            <button type="button" disabled={busy || history.length === 0} title="Save this match so it can be watched step by step later" onClick={() => setReplayName(replayName === null ? defaultReplayName() : null)}>
              Save replay
            </button>
            <button type="button" disabled={busy || project.readOnly} title="Keep the board as it is on screen, to start other matches from it" onClick={() => setScenarioName(scenarioName === null ? uniqueName(`Turn ${view.turn}, ${view.phase.name}`, snap.scenarios.map((x) => x.name)) : null)}>
              Save as scenario
            </button>
            <button type="button" disabled={busy || project.readOnly || (bench.tools?.step ?? history.length) === 0} title="Remember what these moves do, and be told when a change to the game makes them do something else" onClick={() => setTesting(!testing)}>
              Save as card test
            </button>
            <button type="button" disabled={busy} title="Same cards and seed, with the project as it is now" onClick={() => void restart()}>
              Restart
            </button>
            <button type="button" disabled={busy} onClick={() => void endMatch()}>
              New match
            </button>
          </div>
        }
      />
      <div className="row wrap bench-seat">
        <span>Acting as</span>
        <div className="segmented" role="group" aria-label="Acting player">
          {view.players.map((p) => (
            <button key={p.index} type="button" aria-pressed={seat === p.index} onClick={() => setSeat(p.index)}>
              {playerName(p.index)}
            </button>
          ))}
        </div>
        <button type="button" onClick={() => setSeat((seat + 1) % view.players.length)}>
          Switch side
        </button>
        <label className="check">
          <input type="checkbox" checked={followTurn} onChange={(e) => setFollowTurn(e.target.checked)} />
          Follow the turn
        </label>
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
        {bench.ai && bench.ai.length > 0 && (
          <label className="check" title="Stop the computer players from moving, to look at the board or act for them">
            <input type="checkbox" checked={aiPaused} onChange={(e) => setAiPaused(e.target.checked)} />
            Pause the computer
          </label>
        )}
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
        {tools.bar}
        <span className="spacer" />
        <div className="segmented" role="group" aria-label="View">
          <button type="button" aria-pressed={developerView} onClick={() => setDeveloperView(true)}>
            See everything
          </button>
          <button type="button" aria-pressed={!developerView} onClick={() => setDeveloperView(false)}>
            See as {playerName(seat)}
          </button>
        </div>
      </div>
      {warningBox}
      {tools.panel}
      <ComputerStatus table={bench} busy={busy} name={playerName} failed={!!error} onRetry={() => void run(() => benchConnection.aiStep(viewer))} />
      {replayName !== null && (
        <form
          className="panel row wrap"
          aria-label="Save replay"
          onSubmit={(e) => {
            e.preventDefault();
            void saveReplay();
          }}
        >
          <label className="grow">
            Replay name
            <input autoFocus maxLength={80} value={replayName} onChange={(e) => setReplayName(e.target.value)} />
          </label>
          <button type="submit" className="primary" disabled={busy || !replayName.trim()}>
            Save
          </button>
          <button type="button" onClick={() => setReplayName(null)}>
            Cancel
          </button>
          <span className="muted small">Saves all {history.length} steps so far, with the decks and seed.</span>
        </form>
      )}
      {scenarioName !== null && (
        <form
          className="panel row wrap"
          aria-label="Save as scenario"
          onSubmit={(e) => {
            e.preventDefault();
            void saveScenario();
          }}
        >
          <label className="grow">
            Scenario name
            <input autoFocus maxLength={60} value={scenarioName} onChange={(e) => setScenarioName(e.target.value)} />
          </label>
          <button type="submit" className="primary" disabled={busy || !scenarioName.trim()}>
            Save
          </button>
          <button type="button" onClick={() => setScenarioName(null)}>
            Cancel
          </button>
          <span className="muted small">Keeps every card where it is, with its values, counters and changes, and the turn and phase.</span>
        </form>
      )}
      {testing && bench.tools && (
        <SaveCardTest
          key={bench.tools.step ?? history.length}
          to={bench.tools.step ?? history.length}
          steps={history.map((h, i) => {
            const { action, detail } = stepLabel(bench.tools!, i, view);
            return { kind: h.kind, text: detail ?? `${playerName(h.player)}: ${action}` };
          })}
          onClose={() => setTesting(false)}
          onSaved={(name) => {
            setTesting(false);
            setSaved(`Saved the card test “${name}”. It runs by itself after every change; find it in Card tests.`);
          }}
        />
      )}
      {bench.recordsTutorial && <RecordingBar id={bench.recordsTutorial} moves={history.length} disabled={busy || lookingBack || project.readOnly} />}
      {saved && <Notice kind="success">{saved}</Notice>}
      {lookingBack && (
        <Notice kind="info">
          <div className="row wrap" role="region" aria-label="Looking back">
            <span className="grow">
              Looking back at step {bench.tools!.step} of {history.length}. This is the board as it was then; nothing can be done here.
            </span>
            <button type="button" disabled={busy} onClick={() => void lookAt(history.length)}>
              Back to now
            </button>
            <button type="button" className="primary" disabled={busy} title="Undo every step after this one" onClick={() => void undo(history.length - bench.tools!.step!)}>
              Continue from here
            </button>
          </div>
        </Notice>
      )}
      {finished && (
        <Notice kind="success">
          Match over: {winnersWords(view, finished.winners, playerName)} ({finished.reason}).
          <div className="row recap-row">
            <RecapButton key={`${bench.seed}:${bench.commands}`} place="bench" onLook={(step) => void lookAt(step)} />
            <WatchButton source={{ type: "match", place: "bench" }} projectId={projectId} title={matchName()} />
          </div>
        </Notice>
      )}
      {finished && <LossReportPanel table={bench} />}
      {bench.error && <Notice kind="error">{bench.error}</Notice>}
      {error && <Notice kind="error">{error}</Notice>}
      {view.choice && (bench.ai?.some((a) => a.player === view.choice!.player) ? (
        <ChoicePanel view={view} picked={picked} setPicked={setPicked} act={act} />
      ) : (
        <DecisionOverlay
          title="Choice"
          seconds={setup.timer && !bench.recordsTutorial && view.choice.options.length > 0 ? decisionSeconds(snap) : 0}
          paused={busy || lookingBack || tools.paused}
          decisionKey={`${view.version}:${view.choice.prompt}`}
          onTimeout={() => act({ type: "timeOut" }, view.choice!.player)}
        >
          <ChoicePanel view={view} picked={picked} setPicked={setPicked} act={act} />
        </DecisionOverlay>
      ))}
      {!view.choice && view.priority && (
        <div className="panel bench-choice" role="region" aria-label="Respond">
          <p>
            <strong>{playerName(view.priority.player)}</strong> may respond to {view.stack.length ? <strong>{view.stack[view.stack.length - 1].ability}</strong> : <>the end of the {view.phase.name} phase</>}: play a Response-speed card, use a Response-speed ability, or pass.
          </p>
          <div className="row wrap">
            <button type="button" className="primary" disabled={busy} onClick={() => act({ type: "pass" }, view.priority!.player)}>
              Pass
            </button>
            {seat !== view.priority.player && <span className="muted small">You are acting as {playerName(seat)}; cards and abilities you use count for them.</span>}
          </div>
        </div>
      )}

      <FightPanel view={view} act={act} busy={busy || lookingBack} />
      <SecretPanel view={view} seat={seat} act={act} nameOf={playerName} busy={busy || lookingBack} />

      <div className="bench-layout" ref={benchRef}>
        {tools.help.arrows && <TableArrows root={benchRef} view={view} picked={view.choice ? picked : null} />}
        <div className="stack">
          {[...view.players].reverse().map((p) => (
            <PlayerPanel key={p.index} p={p} view={view} act={act}>
              {order(zonesOf(p.index)).map((z) => (
                <ZoneBox key={`${z.zone}-${z.owner}`} z={z} ctx={ctx} act={act} />
              ))}
            </PlayerPanel>
          ))}
          {shared.length > 0 && (
            <section className="panel" aria-label="Shared zones">
              <h3>Shared</h3>
              <div className="bench-zones">
                {order(shared).map((z) => (
                  <ZoneBox key={`${z.zone}-shared`} z={z} ctx={ctx} act={act} />
                ))}
              </div>
            </section>
          )}
        </div>
        <div className="stack">
          {selectedCard ? <Inspector c={selectedCard} ctx={ctx} act={act} zones={view.zones} /> : <p className="muted small panel">Click a card to see it and act with it.</p>}
          <ComputerStudy table={bench} open={studyOpen || undefined} />
          <BossBar view={view} nameOf={(p) => bench.ai?.find((a) => a.player === p)?.name ?? playerName(p)} />
          {!!view.states?.length && (
            <section className="panel" aria-label="Match states">
              <h3>Match states</h3>
              <StatesBar view={view} act={act} />
            </section>
          )}
          <section className="panel" aria-label="Waiting to resolve">
            <h3>Waiting to resolve</h3>
            {view.stack.length === 0 ? (
              <p className="muted small">Nothing.</p>
            ) : (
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
            )}
          </section>
          {bench.tools && <HistoryPanel tools={bench.tools} view={view} busy={busy} lookAt={(n) => void lookAt(n)} />}
          {tools.list}
          <MatchLog view={view} talk={bench.aiTalk} />
        </div>
      </div>
    </div>
  );
}
