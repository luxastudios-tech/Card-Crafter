// The computer opponent on screen: a level picker, a hook that lets the
// computer move whenever a computer seat must act, and a small status line.
// All thinking happens in the engine (`engine::ai`); the screen only asks
// for the next move, one at a time, so every move shows up on the table.
import { WaitingList } from "./waiting";
import { useEffect, useState } from "react";
import type { AiLevel, BenchView, MatchView, SetupItem, TalkLine } from "../api/types";
import { shownInLog } from "../vfx/useTableVisuals";
import { choiceOpponentId, opponentChoice, type Handicap, type OpponentData, type SeatChoice } from "../opponents/model";

type Opponent = SetupItem<OpponentData>;

export const AI_LEVELS: { id: AiLevel; name: string; help: string }[] = [
  { id: "easy", name: "Easy", help: "Looks one move ahead and plays loosely, with the odd mistake." },
  { id: "normal", name: "Normal", help: "Plans its turn like a careful person and expects your best blocks and answers." },
];

/** A saved level from an older version: Medium and Hard are both Normal now. */
export const asAiLevel = (x: unknown): AiLevel | "" => (x === "easy" ? "easy" : x === "normal" || x === "medium" || x === "hard" ? "normal" : "");

export const levelName = (l: AiLevel) => AI_LEVELS.find((x) => x.id === l)?.name ?? l;

/** Pause between computer moves, so each one can be followed on the table. */
export const AI_DELAY_MS = 650;

/**
 * Ask the computer for its next move whenever it has to act and nothing is
 * running. `step` sends one `aiStep`; the new view comes back through the
 * screen's usual update, which runs this again until a person must act.
 */
export function useComputerTurns(table: BenchView | null, busy: boolean, paused: boolean, step: () => void, delay?: number) {
  const due = !!table && !!table.aiToAct && !busy && !paused && table.view.status.type !== "finished";
  // The engine suggests a pause that suits the last move (quick after making
  // mana, longer after playing a card).
  const wait = delay ?? table?.aiPauseMs ?? AI_DELAY_MS;
  useEffect(() => {
    if (!due) return;
    const t = window.setTimeout(step, wait);
    return () => window.clearTimeout(t);
    // The view's version changes with every accepted command.
  }, [due, table?.view.version, table?.commands]);
}

/** "Computer (Normal) is thinking…" and the computer's last move. */
export function ComputerStatus({ table, busy, name, failed, onRetry }: { table: BenchView; busy: boolean; name: (p: number) => string; failed?: boolean; onRetry?: () => void }) {
  if (!table.ai || table.ai.length === 0) return null;
  const finished = table.view.status.type === "finished";
  const acting = table.ai.find((a) => a.player === table.toAct);
  // After a failed computer move the screen stops asking; offer to try again.
  const stuck = !finished && table.aiToAct && !busy && failed && onRetry;
  return (
    <div className="computer-status small" role="status" aria-live="polite">
      {!finished && table.aiToAct && acting ? (
        <span className="badge">
          {name(acting.player)}
          {(acting.name ?? levelName(acting.level)) === name(acting.player) ? "" : ` (${acting.name ?? levelName(acting.level)})`} is {busy ? "thinking…" : stuck ? "waiting" : "about to move…"}
        </span>
      ) : null}
      {stuck && (
        <button type="button" className="small" onClick={onRetry}>
          Let the computer try again
        </button>
      )}
      <TalkBubble table={table} />
      {table.aiNote && <span className="muted"> Last computer move: {table.aiNote}</span>}
      {table.aiWeighed && table.aiWeighed.length > 0 && (
        <span className="muted" title="How much worse each looked than the move it made, in cards">
          {" "}
          Also weighed: {table.aiWeighed.join(", ")}
        </span>
      )}
    </div>
  );
}

/** How long a talk line stays in its speech bubble. */
export const TALK_BUBBLE_MS = 6000;

/** The computer's latest talk line in a speech bubble, for a few seconds. */
export function TalkBubble({ table }: { table: BenchView }) {
  const last = table.aiTalk?.[table.aiTalk.length - 1];
  const key = last ? `${last.seq}:${last.player}:${last.text}` : "";
  const [shown, setShown] = useState<string>("");
  useEffect(() => {
    if (!key) return;
    setShown(key);
    const t = window.setTimeout(() => setShown(""), TALK_BUBBLE_MS);
    return () => window.clearTimeout(t);
  }, [key]);
  if (!last || shown !== key) return null;
  return (
    <div className="talk-bubble" role="note" aria-label={`${last.name} says`}>
      <strong>{last.name}:</strong> “{last.text}”
    </div>
  );
}

/** The match log, newest first, with what the computer said in its place. */
export function MatchLog({ view, talk }: { view: MatchView; talk?: TalkLine[] }) {
  type Row = { key: string; turn: number; text: string; talk: boolean };
  const rows: Row[] = [];
  const lines = talk ?? [];
  let t = 0;
  for (const l of view.log) {
    if (shownInLog(l)) rows.push({ key: `l${l.seq}`, turn: l.turn, text: l.text, talk: false });
    while (t < lines.length && lines[t].seq <= l.seq) {
      rows.push({ key: `t${t}`, turn: lines[t].turn, text: `${lines[t].name}: “${lines[t].text}”`, talk: true });
      t++;
    }
  }
  for (; t < lines.length; t++) rows.push({ key: `t${t}`, turn: lines[t].turn, text: `${lines[t].name}: “${lines[t].text}”`, talk: true });
  return (
    <section className="panel" aria-label="Match log">
      <h3>Log</h3>
      <WaitingList view={view} />
      <ol className="plain-list small bench-log" reversed>
        {rows.reverse().map((r) => (
          <li key={r.key} className={r.talk ? "talk-line" : undefined}>
            <span className="muted">T{r.turn}</span> {r.text}
          </li>
        ))}
      </ol>
    </section>
  );
}

/** A small line of the loser's standing round by round (above the middle: ahead). */
function StandingLine({ standing }: { standing: number[] }) {
  if (standing.length < 2) return null;
  const w = 220;
  const h = 48;
  const top = Math.max(1, ...standing.map((v) => Math.abs(v)));
  const x = (i: number) => (i / (standing.length - 1)) * w;
  const y = (v: number) => h / 2 - (v / top) * (h / 2 - 2);
  const d = standing.map((v, i) => `${i ? "L" : "M"}${x(i).toFixed(1)},${y(v).toFixed(1)}`).join(" ");
  return (
    <svg className="loss-standing" viewBox={`0 0 ${w} ${h}`} width={w} height={h} role="img" aria-label={`Standing by round: ${standing.join(", ")}`}>
      <line x1={0} x2={w} y1={h / 2} y2={h / 2} className="loss-standing-zero" />
      <path d={d} className="loss-standing-path" fill="none" />
    </svg>
  );
}

/** After a developer test match: the losing computer says why it lost. */
export function LossReportPanel({ table }: { table: BenchView }) {
  const r = table.aiReport;
  if (!r) return null;
  return (
    <section className="panel loss-report" aria-label={`Why ${r.name} lost`}>
      <h3>
        Why {r.name} lost{r.onPurpose ? " (on purpose)" : ""}
      </h3>
      <p>
        <strong>{r.verdict}</strong>
      </p>
      <p className="small">{r.how}</p>
      {r.points.length > 0 && (
        <ul className="small">
          {r.points.map((p, i) => (
            <li key={i}>{p}</li>
          ))}
        </ul>
      )}
      {r.standing.length >= 2 && (
        <div className="small muted">
          <div>Its standing round by round (above the line: ahead)</div>
          <StandingLine standing={r.standing} />
        </div>
      )}
    </section>
  );
}

/** What the computer read from the rules, for the curious (and for testing rules). */
export function ComputerStudy({ table, open }: { table: BenchView; open?: boolean }) {
  if (!table.ai || table.ai.length === 0) return null;
  return (
    <details className="panel small computer-study" open={open} aria-label="Computer thinking">
      <summary>What the computer read from the rules</summary>
      {table.ai.map((a) => (
        <div key={a.player}>
          <strong>
            Player {a.player + 1} ({a.name ?? levelName(a.level)})
          </strong>
          {a.stages && a.stages.length > 0 && (
            <>
              <div className="muted">Staged goals now</div>
              <ul className="plain-list" aria-label={`Player ${a.player + 1} staged goals`}>
                {a.stages.map((line, i) => (
                  <li key={i}>{line}</li>
                ))}
              </ul>
            </>
          )}
          <ul className="plain-list">
            {a.study.map((line, i) => (
              <li key={i}>{line}</li>
            ))}
          </ul>
        </div>
      ))}
    </details>
  );
}

/** A saved seat choice: a level, a creator-made opponent (`opp:<id>`), or a person (""). */
export const asSeatChoice = (x: unknown): SeatChoice => (typeof x === "string" && x.startsWith("opp:") && x.length > 4 ? (x as SeatChoice) : asAiLevel(x));

/** The deck a seat should switch to when this opponent is picked: the one it always plays, or its suggestion. */
export function opponentDeck(o: Opponent | undefined): string | null {
  if (!o) return null;
  if (o.data.deck?.type === "always") return o.data.deck.deckId;
  return o.data.suggestedDeckId ?? null;
}

/**
 * What a match start sends for the seats' choices: the built-in levels in
 * `seats`, creator-made opponents in `opponents` (the engine copies them in
 * with their handicap and deck). Throws when a chosen opponent is gone.
 */
export function seatsForStart(choices: SeatChoice[], opponents: Opponent[]): { levels: (AiLevel | null)[]; opponents: (string | null)[] | undefined } {
  const ids = choices.map((c) => choiceOpponentId(c));
  for (const id of ids) {
    if (id && !opponents.some((o) => o.id === id)) throw new Error("A chosen computer opponent no longer exists. Pick who plays that seat again.");
  }
  return {
    levels: choices.map((c) => (c === "easy" || c === "normal" ? c : null)),
    opponents: ids.some((x) => x) ? ids : undefined,
  };
}

/** "Starts from Normal · +5 Health at the start" for the picker. */
function handicapLine(h: Handicap | undefined, nameOf: (id: string) => string): string | null {
  if (!h) return null;
  const words = (m: Record<string, number> | undefined, pool: boolean) =>
    Object.entries(m ?? {})
      .filter(([, n]) => n)
      .map(([id, n]) => `${n > 0 ? "+" : ""}${n} ${nameOf(id)}${pool ? " in the pool" : ""}`);
  const start = [...words(h.start, false), ...words(h.startPools, true), ...(h.startCards ? [`${h.startCards} extra card${h.startCards === 1 ? "" : "s"}`] : [])];
  const turn = [...words(h.perTurn, false), ...words(h.perTurnPools, true), ...(h.cardsPerTurn ? [`${h.cardsPerTurn} extra card${h.cardsPerTurn === 1 ? "" : "s"} drawn`] : [])];
  const parts = [];
  if (start.length) parts.push(`${start.join(", ")} at the start`);
  if (turn.length) parts.push(`${turn.join(", ")} each turn${h.fromRound && h.fromRound > 1 ? ` from round ${h.fromRound}` : ""}`);
  return parts.length ? `Handicap: ${parts.join("; ")}.` : null;
}

/**
 * Pick who plays a seat: a person, the computer at a built-in level, or one
 * of the game's own computer opponents (AI Opponents). `showHidden` lists
 * opponents hidden from players (the test bench does).
 */
export function OpponentPicker({
  label,
  value,
  onChange,
  opponents = [],
  showHidden = false,
  nameOf = (id) => id,
  deckName,
}: {
  label: string;
  value: SeatChoice;
  onChange: (v: SeatChoice, opponent?: Opponent) => void;
  opponents?: Opponent[];
  showHidden?: boolean;
  nameOf?: (id: string) => string;
  deckName?: (id: string) => string | undefined;
}) {
  const oppId = choiceOpponentId(value);
  const listed = opponents.filter((o) => showHidden || !o.data.hidden || o.id === oppId);
  const picked = oppId ? opponents.find((o) => o.id === oppId) : undefined;
  const help = picked ? picked.data.description : AI_LEVELS.find((l) => l.id === value)?.help;
  const always = picked?.data.deck?.type === "always" ? picked.data.deck.deckId : null;
  const hc = handicapLine(picked?.data.handicap, nameOf);
  return (
    <div className="stack tight seat-opponent-note">
      <label title={help}>
        {label}
        <select
          aria-label={label}
          value={value}
          onChange={(e) => {
            const v = asSeatChoice(e.target.value);
            const id = choiceOpponentId(v);
            onChange(v, id ? opponents.find((o) => o.id === id) : undefined);
          }}
        >
          <option value="">A person</option>
          {AI_LEVELS.map((l) => (
            <option key={l.id} value={l.id}>
              Computer ({l.name})
            </option>
          ))}
          {listed.map((o) => (
            <option key={o.id} value={opponentChoice(o.id)}>
              {o.name}
              {o.data.hidden ? " (hidden)" : ""}
            </option>
          ))}
          {oppId && !picked && <option value={value}>(a computer opponent that no longer exists)</option>}
        </select>
      </label>
      {picked && (picked.data.description || hc || always) && (
        <small className="muted">
          {picked.data.description}
          {hc && <> {hc}</>}
          {always && <> Always plays {deckName?.(always) ? `“${deckName(always)}”` : "its own deck"}.</>}
        </small>
      )}
    </div>
  );
}
