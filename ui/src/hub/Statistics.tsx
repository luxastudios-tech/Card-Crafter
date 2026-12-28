// The player's record, drawn like the tabs: the numbers at the left, and at
// the right the cards, decks, opponents and matches behind them.
import { useState } from "react";
import type { Outcome, PlayerStats, Tally } from "../progression/types";
import { played, winRate } from "../progression/model";
import { formatDate } from "../components/ui";
import { Ask } from "./Ask";
import { Bar, cx, Go, HubCard, num, Panel, Pills } from "./bits";
import { useHub } from "./context";
import { HubPage } from "./HubPage";

const WORD: Record<Outcome, string> = { won: "Won", lost: "Lost", drawn: "Draw" };
type Part = "cards" | "decks" | "opponents" | "matches";
const TITLE: Record<Part, string> = { cards: "Cards you play most", decks: "Your decks", opponents: "Opponents", matches: "Latest matches" };

export function Statistics({ stats: s, onClear }: { stats: PlayerStats; onClear?: () => void }) {
  const h = useHub();
  const [asking, setAsking] = useState(false);
  const n = played(s.total);
  const top = Object.entries(s.cards)
    .flatMap(([id, u]) => (h.cards.has(id) ? [{ card: h.cards.get(id)!, u }] : []))
    .sort((a, b) => b.u.played - a.u.played || a.card.name.localeCompare(b.card.name))
    .slice(0, 8);
  const [picked, setPart] = useState<Part>("cards");
  // Matches without a single card played still have the rest to show.
  const part = picked === "cards" && !top.length ? "matches" : picked;
  const sides = played(s.first) > 0 && played(s.second) > 0;
  const facts: [string, string][] = [
    [num(s.total.won), "won"],
    [num(s.total.lost), "lost"],
    [num(s.total.drawn), s.total.drawn === 1 ? "draw" : "draws"],
    [num(s.streak), "wins in a row"],
    [num(s.bestStreak), "longest streak"],
    [n ? (s.turns / n).toFixed(1) : "0", "turns a match"],
  ];

  if (!n)
    return (
      <HubPage title="Statistics">
        <section className="hub-panel stats-none" aria-label="Statistics">
          <h2>No finished matches yet</h2>
          <p className="hub-text">Your record starts with the next match you finish as Player 1.</p>
          <Go small onClick={() => h.go("play")} style={{ width: 300, height: 96 }}>
            Play
          </Go>
        </section>
      </HubPage>
    );
  return (
    <HubPage
      title="Statistics"
      actions={
        <Pills
          label="What to look at"
          value={part}
          onPick={setPart}
          list={[...(top.length ? [{ id: "cards" as const, name: "Cards" }] : []), { id: "decks", name: "Decks" }, { id: "opponents", name: "Opponents" }, { id: "matches", name: "Matches" }]}
        />
      }
      over={
        asking &&
        onClear && (
          <Ask
            title="Clear your statistics?"
            text="Every match in your record for this game is forgotten. Your cards, decks and rewards stay."
            yes="Clear them"
            onNo={() => setAsking(false)}
            onYes={() => {
              setAsking(false);
              onClear();
            }}
          />
        )
      }
    >
      <div className="hub-split" aria-label="Statistics">
        <Panel label="Your record" className="stats-you">
          <Ring part={s.total.won / n} rate={winRate(s.total)} />
          <p className="stats-of">
            {num(n)} {n === 1 ? "match" : "matches"} played
          </p>
          <dl>
            {facts.map(([value, what]) => (
              <div key={what}>
                <dt>{what}</dt>
                <dd>{value}</dd>
              </div>
            ))}
          </dl>
          {sides && (
            <div className="stats-sides">
              <Side name="Going first" t={s.first} />
              <Side name="Going second" t={s.second} />
            </div>
          )}
          <span className="hub-space" />
          {onClear && (
            <button type="button" className="hub-link" onClick={() => setAsking(true)}>
              Clear my statistics
            </button>
          )}
        </Panel>
        <Panel label={TITLE[part]} className="stats-panel">
          <h2 className="hub-sec">{TITLE[part]}</h2>
          <div className="hub-scroll" tabIndex={0} role="group" aria-label={`${TITLE[part]}, list`}>
            {part === "cards" && (
              <ul className="stats-top">
                {top.map(({ card, u }) => (
                  <li key={card.id}>
                    <button type="button" aria-label={`Look at ${card.name}`} onClick={() => h.zoom(card)}>
                      <HubCard card={card} w={214} h={300} />
                    </button>
                    <b>
                      Played {num(u.played)} {u.played === 1 ? "time" : "times"}
                    </b>
                    <em>
                      Won {num(u.won)} of {num(u.matches)} {u.matches === 1 ? "match" : "matches"}
                    </em>
                  </li>
                ))}
              </ul>
            )}
            {part === "decks" && <Tallies rows={Object.values(s.decks)} label="Your decks" />}
            {part === "opponents" && <Tallies rows={Object.values(s.opponents)} label="Opponents" />}
            {part === "matches" && (
              <ul className="stats-rows">
                {s.recent.map((r, i) => (
                  <li key={i} className={r.outcome}>
                    <span className="how">{WORD[r.outcome]}</span>
                    <span className="who">
                      <b>{r.deck}</b>
                      <em>against {r.opponent}</em>
                    </span>
                    <span className="when">
                      {r.turns} {r.turns === 1 ? "turn" : "turns"}
                      <em>{formatDate(r.at)}</em>
                    </span>
                  </li>
                ))}
              </ul>
            )}
          </div>
        </Panel>
      </div>
    </HubPage>
  );
}

function Ring({ part, rate }: { part: number; rate: string }) {
  const r = 104;
  const round = 2 * Math.PI * r;
  return (
    <div className="stats-ring" role="img" aria-label={`Win rate ${rate}`}>
      <svg viewBox="0 0 240 240" aria-hidden>
        <circle cx="120" cy="120" r={r} fill="var(--night-18)" stroke="var(--night-32)" strokeWidth="18" />
        {part > 0 && <circle cx="120" cy="120" r={r} fill="none" stroke="#f5a441" strokeWidth="18" strokeDasharray={`${part * round} ${round}`} transform="rotate(-90 120 120)" />}
        <circle cx="120" cy="120" r="117" fill="none" stroke="var(--metal-71)" strokeWidth="2.5" />
      </svg>
      <span aria-hidden>
        <b>{rate}</b>
        win rate
      </span>
    </div>
  );
}

function Side({ name, t }: { name: string; t: Tally }) {
  return (
    <div>
      <span>
        {name}
        <b>{winRate(t)}</b>
      </span>
      <Bar part={t.won / Math.max(1, played(t))} height={10} label={`${name}: win rate`} />
    </div>
  );
}

function Tallies({ rows, label }: { rows: (Tally & { name: string })[]; label: string }) {
  const list = [...rows].sort((a, b) => played(b) - played(a) || a.name.localeCompare(b.name));
  return (
    <ul className="stats-rows" aria-label={label}>
      {list.map((r, i) => (
        <li key={i} className={cx("tally")}>
          <span className="who">
            <b>{r.name}</b>
            <em>
              {num(played(r))} {played(r) === 1 ? "match" : "matches"}: {num(r.won)} won, {num(r.lost)} lost{r.drawn ? `, ${num(r.drawn)} ${r.drawn === 1 ? "draw" : "draws"}` : ""}
            </em>
          </span>
          <span className="far">
            <Bar part={r.won / Math.max(1, played(r))} height={14} label={`${r.name}: win rate`} />
          </span>
          <span className="rate">{winRate(r)}</span>
        </li>
      ))}
    </ul>
  );
}
