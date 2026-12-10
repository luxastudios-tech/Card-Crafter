// The effect test bench: a developer (hotseat) match on the open project's
// rules and cards. Pick a list of cards for each player, start, then act for
// either player, answer target choices, and read the log. Every action goes
// through the same engine commands the game table will use.
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { termLower } from "../table/terms";
import { Navigate } from "react-router-dom";
import { api, errorMessage } from "../api/client";
import type {
  BenchView,
  Card,
  Deck,
  DeckEntry,
  DeckReport,
  EffectWarning,
  MatchCardView,
  MatchCommand,
  MatchView,
  MatchZoneView,
  OptionView,
  Position,
  SetupSnapshot,
  Viewer,
} from "../api/types";
import { Notice, PageHeader, Section } from "../components/ui";
import { CardFace } from "../render/CardFace";
import { DeckBadge, checkAll } from "./DeckBuilder";
import { useApp } from "../state/AppContext";
import { benchConnection } from "../table/connection";
import { ComputerStatus, ComputerStudy, OpponentPicker, useComputerTurns } from "../table/computer";
import type { AiLevel } from "../api/types";
import { animationsEnabled, setAnimationsEnabled, shownInLog, useTableVisuals } from "../vfx/useTableVisuals";

interface SavedSetup {
  /** Saved deck ids for Player 1 and Player 2. */
  deckIds: [string, string];
  seed: string;
  firstPlayer: string;
  /** Developer testing: start even when a deck breaks the deck rules. */
  allowInvalid: boolean;
  /** The computer plays each seat at this level; empty: you do. */
  computer: [AiLevel | "", AiLevel | ""];
}

const EMPTY_SETUP: SavedSetup = { deckIds: ["", ""], seed: "", firstPlayer: "", allowInvalid: false, computer: ["", ""] };
const asLevel = (x: unknown): AiLevel | "" => (x === "easy" || x === "medium" || x === "hard" ? x : "");
const storageKey = (projectId: string) => `bench-setup:${projectId}`;

function loadSetup(projectId: string): SavedSetup {
  try {
    const raw = localStorage.getItem(storageKey(projectId));
    if (!raw) return EMPTY_SETUP;
    const s = JSON.parse(raw) as Partial<SavedSetup>;
    const ids = Array.isArray(s.deckIds) && s.deckIds.length === 2 ? (s.deckIds.map((x) => (typeof x === "string" ? x : "")) as [string, string]) : EMPTY_SETUP.deckIds;
    const computer: [AiLevel | "", AiLevel | ""] = Array.isArray(s.computer) ? [asLevel(s.computer[0]), asLevel(s.computer[1])] : ["", ""];
    return { deckIds: ids, seed: s.seed ?? "", firstPlayer: s.firstPlayer ?? "", allowInvalid: s.allowInvalid === true, computer };
  } catch {
    return EMPTY_SETUP;
  }
}

/** One card id per copy, leaving out cards no longer in the project. */
export function expand(entries: DeckEntry[], cards: Card[]): string[] {
  const live = new Set(cards.map((c) => c.id));
  return entries.flatMap((e) => (live.has(e.cardId) ? Array<string>(Math.max(0, e.count)).fill(e.cardId) : []));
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

export function DeckChoice({
  index,
  decks,
  reports,
  value,
  onChange,
  cards,
  editLink = true,
}: {
  index: number;
  decks: Deck[];
  reports: Record<string, DeckReport>;
  value: string;
  onChange: (id: string) => void;
  cards?: Map<string, Card>;
  editLink?: boolean;
}) {
  const deck = decks.find((d) => d.id === value);
  const report = deck ? reports[deck.id] : undefined;
  return (
    <div className="panel bench-deck" aria-label={`${playerName(index)} setup`}>
      <h3>{playerName(index)}</h3>
      <label>
        Deck
        <select aria-label={`${playerName(index)} deck`} value={deck ? deck.id : ""} onChange={(e) => onChange(e.target.value)}>
          <option value="">Choose a deck…</option>
          {decks.map((d) => (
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
      {report && !report.valid && (
        <ul className="plain-list small">
          {report.problems.slice(0, 5).map((p, i) => (
            <li key={i} className="danger-text">
              {p.message}
            </li>
          ))}
          {report.problems.length > 5 && <li className="muted">…and {report.problems.length - 5} more</li>}
        </ul>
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
}

/** A card's name, or how a face-down card the viewer may not see is called. */
export function cardName(c: MatchCardView): string {
  return c.hidden ? "Face-down card" : c.name;
}

export function CardTile({ c, ctx }: { c: MatchCardView; ctx: Ctx }) {
  const printed = c.hidden ? undefined : ctx.cards.get(c.cardId);
  const face: Card | null = printed ? { ...printed, name: c.name, values: c.values } : null;
  const choosable = ctx.choosing !== null && ctx.view.choice?.options.some((o) => o.type === "card" && o.instance === c.instance);
  const picked = ctx.choosing?.has(c.instance);
  const cls = ["bench-card", ctx.selected === c.instance ? "selected" : "", choosable ? "choosable" : "", picked ? "picked" : "", c.tapped ? "tapped" : ""].join(" ");
  const name = cardName(c);
  return (
    <li>
      <button type="button" className={cls} data-instance={c.instance} aria-label={`${name} (#${c.instance})`} aria-pressed={ctx.selected === c.instance} onClick={() => ctx.onSelect(c)}>
        {c.hidden ? (
          <span className="bench-card-text bench-card-back">Face down</span>
        ) : face ? (
          <CardFace card={face} snap={ctx.snap} fallback={<span className="bench-card-text">{name}</span>} />
        ) : (
          <span className="bench-card-text">{name}</span>
        )}
        <span className="bench-card-caption small">
          {name}
          {c.leader && <span className="badge good">{leaderLabel(ctx.snap)}</span>}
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
        </span>
      </button>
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
      ) : z.cards.length === 0 && z.count === 0 ? (
        <p className="muted small">Empty</p>
      ) : (
        <ul className={`bench-cards${z.role === "deck" ? " deck" : ""}`}>
          {(z.role === "deck" ? z.cards.slice(0, 1) : z.cards).map((c) => (
            <CardTile key={c.instance} c={c} ctx={ctx} />
          ))}
          {z.role === "deck" && z.cards.length > 1 && <li className="muted small">top card of {z.cards.length}</li>}
          {z.cards.length < z.count && <li className="muted small">{z.count - z.cards.length} hidden</li>}
        </ul>
      )}
    </section>
  );
}

export function Inspector({ c, ctx, act, zones }: { c: MatchCardView; ctx: Ctx; act: (cmd: MatchCommand, player?: number) => void; zones: MatchZoneView[] }) {
  const { snap, view } = ctx;
  const zone = zones.find((z) => z.cards?.some((x) => x.instance === c.instance));
  const printed = ctx.cards.get(c.cardId);
  const ty = snap.cardTypes.find((t) => t.id === c.cardTypeId);
  const playZones = snap.rules.zones.filter((z) => (ty?.data.restrictions.playZones.length ? ty.data.restrictions.playZones.includes(z.id) : z.role === "play"));
  const [playZone, setPlayZone] = useState("");
  const [onto, setOnto] = useState("");
  const [payment, setPayment] = useState<number[]>([]);
  const [moveZone, setMoveZone] = useState("");
  const [moveOwner, setMoveOwner] = useState(String(c.owner));
  const [position, setPosition] = useState<Position>("top");
  const [field, setField] = useState("");
  const [value, setValue] = useState("");
  useEffect(() => {
    setPlayZone("");
    setOnto("");
    setPayment([]);
    setMoveZone("");
    setMoveOwner(String(c.owner));
    setField("");
    setValue("");
  }, [c.instance, c.owner]);
  const controllerCards = zones.filter((z) => z.role !== "deck").flatMap((z) => (z.cards ?? []).filter((x) => x.controller === c.controller && x.instance !== c.instance));
  const inPlay = zones.filter((z) => z.role === "play").flatMap((z) => z.cards ?? []);
  const inHand = zone?.role === "hand";
  const numberFields = (ty?.data.fields ?? []).filter((f) => ["text", "longText", "number", "boolean", "choice"].includes(f.kind));
  const moveTarget = snap.rules.zones.find((z) => z.id === moveZone);
  // Face up, face down or the player's choice: the card type and keywords decide.
  const face = view.actions?.play.find((p) => p.instance === c.instance)?.face ?? c.playFace ?? "up";
  // A player's own view lists the cards they may reveal; the developer view allows any of theirs in play.
  const canReveal = c.faceDown && !c.hidden && (view.actions ? (view.actions.reveal ?? []).includes(c.instance) : view.reveal !== false && zone?.role === "play");

  function play() {
    act({ type: "playCard", instance: c.instance, zone: playZone || null, onto: onto ? Number(onto) : null, payment }, c.controller);
  }
  function playFaceDown() {
    act({ type: "playCard", instance: c.instance, zone: playZone || null, onto: onto ? Number(onto) : null, payment, faceDown: true }, c.controller);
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
          #{c.instance} · {zone?.name ?? "?"} · owner {playerName(c.owner)}
          {c.controller !== c.owner ? ` · controlled by ${playerName(c.controller)}` : ""}
          {c.tapped ? ` · ${termLower(view.terms, "tapped")}` : ""}
          {c.faceDown ? ` · ${termLower(view.terms, "faceDown")}` : ""}
        </span>
      </div>
      {printed && !c.hidden && <CardFace card={{ ...printed, name: c.name, values: c.values }} snap={snap} className="bench-inspect-face" />}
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
      {c.changed.length > 0 && (
        <p className="small">
          Changed this match:{" "}
          {c.changed.map((k) => (
            <span key={k} className="mono">
              {(ty?.data.fields.find((f) => f.id === k)?.label ?? k) + " " + JSON.stringify(c.values[k] ?? null) + "  "}
            </span>
          ))}
        </p>
      )}
      {Object.keys(c.counters).length > 0 && (
        <p className="small">
          Counters:{" "}
          {Object.entries(c.counters).map(([k, n]) => (
            <span key={k} className="badge">
              {k} {n}
            </span>
          ))}
        </p>
      )}

      {inHand && (
        <div className="stack tight">
          <h4>Play as {playerName(c.controller)}</h4>
          <div className="row wrap">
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
          <div className="row wrap">
            {c.activated.map((a) => (
              <button
                key={a.id}
                type="button"
                disabled={a.oncePerTurn && a.usedThisTurn}
                title={a.oncePerTurn ? (a.usedThisTurn ? "Already used this turn" : "Once per turn") : undefined}
                onClick={() => act({ type: "activate", instance: c.instance, ability: a.id, payment }, c.controller)}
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

export function ChoicePanel({ view, picked, setPicked, act }: { view: MatchView; picked: Set<number>; setPicked: (s: Set<number>) => void; act: (cmd: MatchCommand, player?: number) => void }) {
  const choice = view.choice!;
  const keyOf = (o: OptionView) => (o.type === "card" ? o.instance : o.type === "player" ? -1 - o.player : -1000 - o.index);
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
  return (
    <div className="panel bench-choice" role="region" aria-label="Choice">
      <strong>
        {playerName(choice.player)}: {choice.prompt}
      </strong>
      <span className="muted small">
        Pick {choice.min === choice.max ? choice.min : `${choice.min} to ${choice.max}`}. You can also click cards on the table.
      </span>
      {choice.options.length === 0 ? (
        <p className="muted small">Only {playerName(choice.player)} can see the options. Switch to their view.</p>
      ) : (
        <div className="row wrap">
          {choice.options.map((o) => (
            <label key={keyOf(o)} className="check">
              <input type={choice.max === 1 ? "radio" : "checkbox"} name="bench-choice" checked={picked.has(keyOf(o))} onChange={() => toggle(o)} />
              {optionLabel(o)}
              {o.type === "card" && <span className="muted small"> #{o.instance}</span>}
            </label>
          ))}
        </div>
      )}
      <div className="row">
        <button type="button" className="primary" disabled={!ok} onClick={() => act({ type: "choose", options: chosen }, choice.player)}>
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

// ------------------------------------------------------------------ screen


export function TestBench() {
  const { project } = useApp();
  const projectId = project?.summary.id ?? "";
  const [snap, setSnap] = useState<SetupSnapshot | null>(null);
  const [cards, setCards] = useState<Card[]>([]);
  const [decks, setDecks] = useState<Deck[]>([]);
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

  const viewer: Viewer = developerView ? { type: "developer" } : { type: "player", player: seat };

  const load = useCallback(async () => {
    if (!projectId) return;
    setError(null);
    try {
      const [s, c, report, running, saved] = await Promise.all([api.getSetup(), api.listCards({}), api.customEffectReport(), benchConnection.view({ type: "developer" }), api.listDecks()]);
      setSnap(s);
      setDecks(saved);
      setReports(await checkAll(saved));
      setCards(c);
      setWarnings(report.warnings);
      setSetup(loadSetup(projectId));
      setBench(running);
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
    try {
      const v = await f();
      setBench(v);
      setPicked(new Set());
      if (v && selected !== null && !v.view.zones.some((z) => z.cards?.some((c) => c.instance === selected))) setSelected(null);
      if (v && followTurn) setSeat(v.view.choice ? v.view.choice.player : v.view.priority ? v.view.priority.player : v.view.activePlayer);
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
        const v = await benchConnection.view(viewer);
        if (current) setBench(v);
      } catch (e) {
        if (current) setError(errorMessage(e));
      }
    })();
    return () => {
      current = false;
    };
  }, [seat, developerView]);

  useComputerTurns(bench, busy, aiPaused, () => void run(() => benchConnection.aiStep(viewer)));

  const cardMap = useMemo(() => new Map(cards.map((c) => [c.id, c])), [cards]);
  const benchRef = useRef<HTMLDivElement>(null);
  const [animations, setAnimations] = useState(animationsEnabled);
  useTableVisuals(benchRef, bench?.view, snap, cardMap, animations);

  if (!project) return <Navigate to="/projects" replace />;
  if (!loaded || !snap) return <p className="muted">{error ?? "Loading…"}</p>;

  const chosen = setup.deckIds.map((id) => decks.find((d) => d.id === id));
  const invalid = chosen.some((d) => d && reports[d.id] && !reports[d.id].valid);
  const canStart = chosen.every((d) => d && deckSize(d) > 0) && (!invalid || setup.allowInvalid);
  const start = () =>
    run(async () => {
      // Pick up edits made since the screen opened.
      const [c, report, saved] = await Promise.all([api.listCards({}), api.customEffectReport(), api.listDecks()]);
      setCards(c);
      setWarnings(report.warnings);
      setDecks(saved);
      const rs = await checkAll(saved);
      setReports(rs);
      const picked = setup.deckIds.map((id) => saved.find((d) => d.id === id));
      if (picked.some((d) => !d)) throw new Error("A chosen deck no longer exists. Pick the decks again.");
      const [a, b] = picked as [Deck, Deck];
      const broken = [a, b].filter((d) => rs[d.id] && !rs[d.id].valid);
      if (broken.length > 0 && !setup.allowInvalid) {
        throw new Error(`${broken.map((d) => `"${d.name}"`).join(" and ")} ${broken.length === 1 ? "breaks" : "break"} the deck rules. Fix it in the Deck Builder, or tick "Allow decks that break the rules".`);
      }
      const seed = setup.seed.trim() ? Number(setup.seed) : null;
      const s = await api.getSetup();
      setSnap(s);
      const seats = setup.computer.some((x) => x) ? setup.computer.map((ai) => (ai ? { ai } : {})) : [];
      return benchConnection.start({ decks: [expand(a.cards, c), expand(b.cards, c)], leaders: [leaderOf(a, c, s), leaderOf(b, c, s)], seed, firstPlayer: setup.firstPlayer === "" ? null : Number(setup.firstPlayer), seats }, viewer);
    });
  const restart = () =>
    run(async () => {
      const [s, c, report] = await Promise.all([api.getSetup(), api.listCards({}), api.customEffectReport()]);
      setSnap(s);
      setCards(c);
      setWarnings(report.warnings);
      return benchConnection.restart(viewer);
    });
  const act = (cmd: MatchCommand, player?: number) => void run(() => benchConnection.send(player ?? seat, cmd, viewer));
  const endMatch = () =>
    run(async () => {
      await benchConnection.end();
      return null;
    });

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
        ) : decks.length === 0 ? (
          <Notice>
            This project has no decks yet. Build two in the <a href="#/decks">Deck Builder</a> (it can also add the demo decks).
          </Notice>
        ) : (
          <div className="grid-2">
            {[0, 1].map((i) => (
              <DeckChoice
                key={i}
                index={i}
                decks={decks}
                cards={cardMap}
                reports={reports}
                value={setup.deckIds[i]}
                onChange={(id) => saveSetup({ ...setup, deckIds: (i === 0 ? [id, setup.deckIds[1]] : [setup.deckIds[0], id]) as [string, string] })}
              />
            ))}
          </div>
        )}
        <Section title="Match">
          <div className="row wrap">
            <label>
              Goes first
              <select aria-label="Goes first" value={setup.firstPlayer} onChange={(e) => saveSetup({ ...setup, firstPlayer: e.target.value })}>
                <option value="">As the rules say</option>
                <option value="0">Player 1</option>
                <option value="1">Player 2</option>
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
            {[0, 1].map((i) => (
              <OpponentPicker
                key={i}
                label={`${playerName(i)} is played by`}
                value={setup.computer[i]}
                onChange={(v) => saveSetup({ ...setup, computer: (i === 0 ? [v, setup.computer[1]] : [setup.computer[0], v]) as [AiLevel | "", AiLevel | ""] })}
              />
            ))}
            <button type="button" className="primary" disabled={busy || !canStart} onClick={() => void start()}>
              Start match
            </button>
          </div>
          {invalid && !setup.allowInvalid && <p className="small danger-text">A chosen deck breaks the deck rules. Fix it in the Deck Builder, or allow it for testing.</p>}
          <p className="muted small">The same seed and decks always deal the same match. A computer player moves on its own and sees only what that player could; pick it for both seats to watch two computers play.</p>
        </Section>
        {error && <Notice kind="error">{error}</Notice>}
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
    choosing: view.choice ? picked : null,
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
            {view.mulligan !== undefined ? `Before the first turn · ${playerName(view.mulligan)} is deciding whether to mulligan` : `Turn ${view.turn} · ${playerName(view.activePlayer)}'s turn · ${view.phase.name}`}
            <span className="muted small"> · seed {bench.seed}</span>
          </span>
        }
        actions={
          <div className="row wrap">
            <button type="button" disabled={busy || !!finished} onClick={() => act({ type: "nextPhase" }, view.activePlayer)}>
              Next phase
            </button>
            <button type="button" disabled={busy || !!finished} onClick={() => act({ type: "endTurn" }, view.activePlayer)}>
              End turn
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
        {bench.ai && bench.ai.length > 0 && (
          <label className="check" title="Stop the computer players from moving, to look at the board or act for them">
            <input type="checkbox" checked={aiPaused} onChange={(e) => setAiPaused(e.target.checked)} />
            Pause the computer
          </label>
        )}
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
      <ComputerStatus table={bench} busy={busy} name={playerName} failed={!!error} onRetry={() => void run(() => benchConnection.aiStep(viewer))} />
      {finished && (
        <Notice kind="success">
          Match over: {finished.winners.length ? `${finished.winners.map(playerName).join(" and ")} won` : "no winner"} ({finished.reason}).
        </Notice>
      )}
      {bench.error && <Notice kind="error">{bench.error}</Notice>}
      {error && <Notice kind="error">{error}</Notice>}
      {view.choice && <ChoicePanel view={view} picked={picked} setPicked={setPicked} act={act} />}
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

      <div className="bench-layout" ref={benchRef}>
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
          <ComputerStudy table={bench} />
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
          <section className="panel" aria-label="Match log">
            <h3>Log</h3>
            <ol className="plain-list small bench-log" reversed>
              {[...view.log].reverse().filter(shownInLog).map((l) => (
                <li key={l.seq}>
                  <span className="muted">T{l.turn}</span> {l.text}
                </li>
              ))}
            </ol>
          </section>
        </div>
      </div>
    </div>
  );
}
