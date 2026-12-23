// The player's record in a game: wins and losses, by deck and by opponent,
// the cards they play most and their latest matches.
import { useState } from "react";
import type { Card, SetupSnapshot } from "../api/types";
import { ConfirmDialog, formatDate } from "../components/ui";
import { CardFace } from "../render/CardFace";
import { played, winRate } from "./model";
import type { Outcome, PlayerStats, Tally } from "./types";

const OUTCOME: Record<Outcome, string> = { won: "Won", lost: "Lost", drawn: "Draw" };

function Groups({ title, rows, what }: { title: string; rows: (Tally & { name: string })[]; what: string }) {
  if (!rows.length) return null;
  const sorted = [...rows].sort((a, b) => played(b) - played(a) || a.name.localeCompare(b.name));
  return (
    <section className="stack tight" aria-label={title}>
      <h3>{title}</h3>
      <table className="table stats-table">
        <thead>
          <tr>
            <th scope="col">{what}</th>
            <th scope="col">Matches</th>
            <th scope="col">Won</th>
            <th scope="col">Lost</th>
            <th scope="col">Win rate</th>
          </tr>
        </thead>
        <tbody>
          {sorted.map((r, i) => (
            <tr key={i}>
              <th scope="row">{r.name}</th>
              <td>{played(r)}</td>
              <td>{r.won}</td>
              <td>{r.lost}</td>
              <td>
                <span className="stats-rate">
                  <span className="stats-bar" aria-hidden>
                    <span style={{ width: `${played(r) ? (r.won / played(r)) * 100 : 0}%` }} />
                  </span>
                  {winRate(r)}
                </span>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </section>
  );
}

export function StatsView({ stats, cards, snap, onClear }: { stats: PlayerStats; cards: Map<string, Card>; snap: SetupSnapshot; onClear?: () => Promise<void> }) {
  const [asking, setAsking] = useState(false);
  const n = played(stats.total);
  if (n === 0)
    return (
      <p className="muted" aria-label="Statistics">
        No finished matches yet. Your record starts with the next match you finish as Player 1.
      </p>
    );
  const top = Object.entries(stats.cards)
    .filter(([id]) => cards.has(id))
    .sort((a, b) => b[1].played - a[1].played || cards.get(a[0])!.name.localeCompare(cards.get(b[0])!.name))
    .slice(0, 5);
  const tiles: [string, string][] = [
    ["Matches", String(n)],
    ["Won", String(stats.total.won)],
    ["Lost", String(stats.total.lost)],
    ...(stats.total.drawn ? ([["Draws", String(stats.total.drawn)]] as [string, string][]) : []),
    ["Win rate", winRate(stats.total)],
    ["Wins in a row", String(stats.streak)],
    ["Longest streak", String(stats.bestStreak)],
    ["Turns per match", (stats.turns / n).toFixed(1)],
    ...(played(stats.first) && played(stats.second)
      ? ([
          ["Win rate going first", winRate(stats.first)],
          ["Win rate going second", winRate(stats.second)],
        ] as [string, string][])
      : []),
  ];
  return (
    <div className="stack stats-view" aria-label="Statistics">
      <dl className="stats-tiles">
        {tiles.map(([label, value]) => (
          <div key={label} className="stats-tile">
            <dt>{label}</dt>
            <dd>{value}</dd>
          </div>
        ))}
      </dl>
      {top.length > 0 && (
        <section className="stack tight" aria-label="Cards you play most">
          <h3>Cards you play most</h3>
          <ul className="plain-list stats-cards">
            {top.map(([id, u]) => (
              <li key={id}>
                <CardFace card={cards.get(id)!} snap={snap} width="100%" />
                <strong>{cards.get(id)!.name}</strong>
                <span className="small muted">
                  Played {u.played} time{u.played === 1 ? "" : "s"}
                </span>
                <span className="small muted">
                  Won {u.won} of {u.matches} match{u.matches === 1 ? "" : "es"}
                </span>
              </li>
            ))}
          </ul>
        </section>
      )}
      <Groups title="Your decks" what="Deck" rows={Object.values(stats.decks)} />
      <Groups title="Opponents" what="Opponent" rows={Object.values(stats.opponents)} />
      <section className="stack tight" aria-label="Latest matches">
        <h3>Latest matches</h3>
        <ul className="plain-list stats-recent">
          {stats.recent.map((r, i) => (
            <li key={i}>
              <span className={`badge ${r.outcome === "won" ? "good" : r.outcome === "lost" ? "bad" : ""}`}>{OUTCOME[r.outcome]}</span>
              <span>
                {r.deck} against {r.opponent}
              </span>
              <span className="small muted">
                {r.turns} turn{r.turns === 1 ? "" : "s"} · {formatDate(r.at)}
              </span>
            </li>
          ))}
        </ul>
      </section>
      {onClear && (
        <div>
          <button type="button" className="danger" onClick={() => setAsking(true)}>
            Clear my statistics
          </button>
        </div>
      )}
      {asking && onClear && (
        <ConfirmDialog
          title="Clear statistics"
          message="Forget every match in your record for this game? Your cards, decks and rewards stay."
          confirmLabel="Clear"
          danger
          onCancel={() => setAsking(false)}
          onConfirm={() => {
            setAsking(false);
            void onClear();
          }}
        />
      )}
    </div>
  );
}
