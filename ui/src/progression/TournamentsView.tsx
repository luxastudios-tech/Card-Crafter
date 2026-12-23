// Tournaments as a player sees them: which there are, the bracket or the
// table of the one being played, and past results.
import { useEffect, useState, type ReactNode } from "react";
import { api, assetUrl, errorMessage } from "../api/client";
import type { Card, SetupSnapshot } from "../api/types";
import { formatDate } from "../components/ui";
import { RewardChips } from "./GoalsView";
import { priceText } from "./goals";
import { ordinal, roundName, tournamentText } from "./tournaments";
import type { PairingView, TournamentRules, TournamentView, TournamentsState } from "./tournamentTypes";

type Named = { snap: SetupSnapshot; cards: Map<string, Card> };

function Prizes({ t, snap, cards }: Named & { t: TournamentRules }) {
  const prizes = [...(t.prizes ?? [])].filter((p) => p.rewards.length).sort((a, b) => a.place - b.place);
  if (!prizes.length) return null;
  let from = 0;
  return (
    <dl className="tournament-prizes" aria-label="Prizes">
      {prizes.map((p) => {
        const first = from + 1;
        from = p.place;
        return (
          <div key={p.place}>
            <dt>{first >= p.place ? ordinal(p.place) : `${ordinal(first)} to ${ordinal(p.place)}`}</dt>
            <dd>
              <RewardChips rewards={p.rewards} snap={snap} cards={cards} />
            </dd>
          </div>
        );
      })}
    </dl>
  );
}

/** The tournaments to enter. Without `onEnter`: only to look at. */
export function TournamentChoices({ snap, cards, busy, onEnter }: Named & { busy?: boolean; onEnter?: (id: string) => void }) {
  const list = snap.rules.progression?.tournaments ?? [];
  if (!list.length) return <p className="muted">This game has no tournaments.</p>;
  return (
    <ul className="tournament-choices" aria-label="Tournaments">
      {list.map((t) => (
        <li key={t.id} aria-label={t.name}>
          {t.imageAssetId && <img src={assetUrl(t.imageAssetId)} alt="" />}
          <h3>{t.name}</h3>
          <span className="small">{tournamentText(t)}</span>
          {t.description && <p>{t.description}</p>}
          <Prizes t={t} snap={snap} cards={cards} />
          <div className="row">
            <button type="button" className="primary" disabled={busy || !onEnter} aria-label={`Enter ${t.name}`} onClick={() => onEnter?.(t.id)}>
              Enter
            </button>
            <span className="small">{t.entry?.amount ? `Costs ${priceText(snap.rules, t.entry)}` : "Free"}</span>
          </div>
        </li>
      ))}
    </ul>
  );
}

const nameOf = (v: TournamentView, i: number | null | undefined) => (i === null || i === undefined ? "" : i === 0 ? "You" : v.players[i]);

function Match({ v, p, live }: { v: TournamentView; p: PairingView; live: boolean }) {
  const played = p.games > 0;
  return (
    <li className={`tournament-match${live ? " live" : ""}`}>
      {p.sides.map((s, i) => (
        <span key={i} className={`${s === 0 ? "me " : ""}${p.winner !== undefined && p.winner === s ? "won" : p.winner !== undefined ? "out" : ""}`}>
          <span>{s === null ? "No opponent" : nameOf(v, s)}</span>
          {played && s !== null && <b>{p.wins[i]}</b>}
        </span>
      ))}
    </li>
  );
}

export function Bracket({ v }: { v: TournamentView }) {
  // Rounds nobody reached yet, with half as many matches each.
  const empty = Array.from({ length: v.roundCount - v.rounds.length }, (_, i) => Math.max(1, v.rounds[0].length >> (v.rounds.length + i)));
  return (
    <div className="tournament-bracket" role="group" aria-label="Bracket">
      {v.rounds.map((round, r) => (
        <section key={r} aria-label={roundName(v.format, r, v.roundCount)}>
          <h4>{roundName(v.format, r, v.roundCount)}</h4>
          <ol>
            {round.map((p, i) => (
              <Match key={i} v={v} p={p} live={!!v.next && r === v.round && p.sides.includes(0)} />
            ))}
          </ol>
        </section>
      ))}
      {empty.map((n, i) => (
        <section key={`e${i}`} aria-hidden>
          <h4>{roundName(v.format, v.rounds.length + i, v.roundCount)}</h4>
          <ol>
            {Array.from({ length: n }, (_, k) => (
              <li key={k} className="tournament-match open">
                <span>?</span>
                <span>?</span>
              </li>
            ))}
          </ol>
        </section>
      ))}
    </div>
  );
}

export function League({ v }: { v: TournamentView }) {
  return (
    <div className="tournament-league">
      <table aria-label="Standings">
        <thead>
          <tr>
            <th />
            <th>Player</th>
            <th>Won</th>
            <th>Lost</th>
            <th>Games</th>
          </tr>
        </thead>
        <tbody>
          {v.standings.map((s) => (
            <tr key={s.entrant} className={s.entrant === 0 ? "me" : ""}>
              <td>{s.place}</td>
              <td>{nameOf(v, s.entrant)}</td>
              <td>{s.won}</td>
              <td>{s.lost}</td>
              <td>
                {s.gamesWon}–{s.gamesLost}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      <section aria-label="Your matches">
        <h4>Your matches</h4>
        <ol>
          {v.rounds.flatMap((round, r) => round.filter((p) => p.sides.includes(0)).map((p) => <Match key={r} v={v} p={p} live={!!v.next && r === v.round} />))}
        </ol>
      </section>
    </div>
  );
}

/** The tournament being played, or the one just finished. */
export function TournamentBoard({ v, name, snap, cards, rules, children }: Named & { v: TournamentView; name: string; rules?: TournamentRules; /** What to do next. */ children?: ReactNode }) {
  const n = v.next;
  return (
    <section className="stack tournament" aria-label={name}>
      <h3>{name}</h3>
      {v.place !== undefined ? (
        <p className="tournament-result" aria-label="Result">
          {v.place === 1 ? "You won the tournament!" : `You finished ${ordinal(v.place)} of ${v.players.length}.`}
        </p>
      ) : (
        n && (
          <p aria-label="Next match">
            <strong>
              {roundName(v.format, v.round, v.roundCount)}: you against {nameOf(v, n.rival)}
            </strong>
            {v.bestOf > 1 && `, game ${n.game}. Best of ${v.bestOf}: ${n.score[0]} to ${n.score[1]}.`}
          </p>
        )
      )}
      {children}
      {v.format === "bracket" ? <Bracket v={v} /> : <League v={v} />}
      {rules && v.place === undefined && <Prizes t={rules} snap={snap} cards={cards} />}
    </section>
  );
}

export function TournamentHistory({ history }: { history: TournamentsState["history"] }) {
  if (!history.length) return null;
  return (
    <section className="stack tight" aria-label="Past tournaments">
      <h3>Past tournaments</h3>
      <ul className="plain-list">
        {history.slice(0, 10).map((h, i) => (
          <li key={i} className="row">
            <strong>{h.name}</strong>
            <span>
              {ordinal(h.place)} of {h.players}
            </span>
            <span className="small muted">{formatDate(h.at)}</span>
          </li>
        ))}
      </ul>
    </section>
  );
}

/** What a new player finds, for the studio. */
export function TournamentsPreview() {
  const [data, setData] = useState<Named | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    void Promise.all([api.getSetup(), api.listCards({})])
      .then(([snap, c]) => setData({ snap, cards: new Map(c.map((x) => [x.id, x])) }))
      .catch((e) => setError(errorMessage(e)));
  }, []);
  if (!data) return <p className="muted">{error ?? "Loading…"}</p>;
  return (
    <div className="stack">
      <TournamentChoices {...data} />
      <p className="small muted">Tournaments are played in Homebrew Player.</p>
    </div>
  );
}
