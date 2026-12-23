// The recap of a finished match: how the resources went, when the match
// turned, the cards that did the most, and what happened turn by turn.
import { useId, useState } from "react";
import { createPortal } from "react-dom";
import { errorMessage } from "../api/client";
import { Modal, Notice } from "../components/ui";
import { matchApi, type MatchPlace, type Recap, type ResourceChart } from "./matchTools";

/** "Match recap": works it out when pressed and shows it in a window. `onLook`: show the board at that step. */
export function RecapButton({ place, onLook }: { place: MatchPlace; onLook?: (step: number) => void }) {
  const [recap, setRecap] = useState<Recap | null>(null);
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const show = async () => {
    setError(null);
    setBusy(true);
    try {
      if (!recap) setRecap(await matchApi.recap(place));
      setOpen(true);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <>
      <button type="button" disabled={busy} onClick={() => void show()}>
        {busy ? "Looking back at the match…" : "Match recap"}
      </button>
      {error && <Notice kind="error">{error}</Notice>}
      {/* Outside the pop-up the button may sit in, which would clip it. */}
      {open && recap && createPortal(
        <Modal title="Match recap" onClose={() => setOpen(false)}>
          <MatchRecap
            recap={recap}
            onLook={
              onLook &&
              ((step) => {
                setOpen(false);
                onLook(step);
              })
            }
          />
          <div className="modal-actions">
            <button type="button" onClick={() => setOpen(false)}>
              Close
            </button>
          </div>
        </Modal>,
        document.body,
      )}
    </>
  );
}

export function MatchRecap({ recap, onLook }: { recap: Recap; onLook?: (step: number) => void }) {
  const [chartId, setChartId] = useState(recap.charts[0]?.id);
  const chart = recap.charts.find((c) => c.id === chartId);
  const turning = recap.turning;
  const turned = (turn: number) => !!turning && turn >= turning.fromTurn && turn <= turning.toTurn;
  return (
    <div className="stack recap">
      <p>
        <strong>{recap.winners.length ? `${recap.winners.map((p) => recap.players[p]).join(" and ")} won` : "No winner"}</strong> on turn {recap.turns}: {recap.reason}.
      </p>
      {turning && (
        <section aria-label="Turning point" className="recap-turning">
          <h3>Turning point</h3>
          <p>{turning.text}</p>
          <ul className="small">
            {recap.timeline.filter((t) => turned(t.turn)).flatMap((t) => t.lines.map((l, i) => <li key={`${t.turn}:${i}`}>{l}</li>))}
          </ul>
        </section>
      )}
      {chart && (
        <section aria-label="Resources over the match">
          <div className="row wrap">
            <h3>{chart.name} over the match</h3>
            {recap.charts.length > 1 && (
              <select className="small" aria-label="Resource shown" value={chart.id} onChange={(e) => setChartId(e.target.value)}>
                {recap.charts.map((c) => (
                  <option key={c.id} value={c.id}>
                    {c.name}
                  </option>
                ))}
              </select>
            )}
          </div>
          <ResourceLines key={chart.id} chart={chart} players={recap.players} mark={turning} />
        </section>
      )}
      {recap.cards.length > 0 && (
        <section aria-label="Cards that did the most">
          <h3>Cards that did the most</h3>
          <ol className="recap-cards">
            {recap.cards.map((c) => (
              <li key={`${c.player}:${c.cardId}`}>
                <strong>{c.name}</strong> <span className="muted small">{recap.players[c.player]}</span>
                <div className="small">{c.text}</div>
              </li>
            ))}
          </ol>
        </section>
      )}
      <section aria-label="Turn by turn">
        <h3>Turn by turn</h3>
        <ol className="plain-list recap-turns">
          {recap.timeline.map((t) => (
            <li key={t.turn} className={turned(t.turn) ? "turned" : undefined}>
              <div className="row">
                <strong className="grow">
                  Turn {t.turn}, {recap.players[t.player]}
                </strong>
                {onLook && (
                  <button type="button" className="link small" aria-label={`Show the board after turn ${t.turn}`} onClick={() => onLook(t.step)}>
                    Show the board
                  </button>
                )}
              </div>
              {t.lines.length > 0 ? t.lines.map((l, i) => <div key={i} className="small">{l}</div>) : <div className="small muted">Nothing was played.</div>}
            </li>
          ))}
        </ol>
      </section>
    </div>
  );
}

const W = 600;
const H = 200;
const LEFT = 44;
const RIGHT = 12;
const TOP = 10;
const BOTTOM = 26;

/** Round steps for an axis from `lo` to `hi`, about four of them. */
export function ticks(lo: number, hi: number): number[] {
  const raw = Math.max(1, (hi - lo) / 4);
  const unit = 10 ** Math.floor(Math.log10(raw));
  const step = Math.max(1, [1, 2, 5, 10].map((m) => m * unit).find((s) => s >= raw)!);
  const out = [];
  for (let v = Math.floor(lo / step) * step; ; v += step) {
    out.push(v);
    if (v >= hi) return out;
  }
}

/** One line per player, by turn, with the amounts of the turn pointed at. */
function ResourceLines({ chart, players, mark }: { chart: ResourceChart; players: string[]; mark: Recap["turning"] }) {
  const [at, setAt] = useState<number | null>(null);
  const label = useId();
  const turns = chart.players[0].length - 1;
  const all = chart.players.flat();
  const axis = ticks(Math.min(0, ...all), Math.max(1, ...all));
  const [lo, hi] = [axis[0], axis[axis.length - 1]];
  const x = (t: number) => LEFT + (turns === 0 ? 0 : (t / turns) * (W - LEFT - RIGHT));
  const y = (v: number) => TOP + ((hi - v) / (hi - lo)) * (H - TOP - BOTTOM);
  const every = Math.max(1, Math.ceil(turns / 10));
  const when = (t: number) => (t === 0 ? "Start" : `Turn ${t}`);
  const point = (e: React.MouseEvent<SVGSVGElement>) => {
    const box = e.currentTarget.getBoundingClientRect();
    if (box.width === 0) return;
    const px = ((e.clientX - box.left) / box.width) * W;
    setAt(Math.min(turns, Math.max(0, Math.round(((px - LEFT) / (W - LEFT - RIGHT)) * turns))));
  };
  return (
    <div className="recap-chart">
      <div className="row wrap recap-legend" id={label}>
        {players.map((n, p) => (
          <span key={p}>
            <i className={`recap-key recap-player-${p % 8}`} aria-hidden /> {n}
          </span>
        ))}
      </div>
      <div className="recap-plot">
        <svg viewBox={`0 0 ${W} ${H}`} role="img" aria-label={`${chart.name} of ${players.join(" and ")}, turn by turn`} aria-describedby={label} onMouseMove={point} onMouseLeave={() => setAt(null)}>
          {mark && <rect className="recap-mark" x={x(mark.fromTurn - 1)} width={Math.max(2, x(mark.toTurn) - x(mark.fromTurn - 1))} y={TOP} height={H - TOP - BOTTOM} />}
          {axis.map((v) => (
            <g key={v}>
              <line className="recap-grid" x1={LEFT} x2={W - RIGHT} y1={y(v)} y2={y(v)} />
              <text className="recap-tick" x={LEFT - 6} y={y(v) + 4} textAnchor="end">
                {v}
              </text>
            </g>
          ))}
          {Array.from({ length: Math.floor(turns / every) + 1 }, (_, i) => i * every).map((t) => (
            <text key={t} className="recap-tick" x={x(t)} y={H - 8} textAnchor="middle">
              {t === 0 ? "Start" : t}
            </text>
          ))}
          {at !== null && <line className="recap-cross" x1={x(at)} x2={x(at)} y1={TOP} y2={H - BOTTOM} />}
          {chart.players.map((v, p) => (
            <g key={p} className={`recap-player-${p % 8}`}>
              <path className="recap-line" d={v.map((n, t) => `${t ? "L" : "M"}${x(t).toFixed(1)},${y(n).toFixed(1)}`).join("")} />
              <circle className="recap-dot" cx={x(at ?? turns)} cy={y(v[at ?? turns])} r={4.5} />
            </g>
          ))}
        </svg>
        {at !== null && (
          <div className={`recap-tip small${at > turns / 2 ? " left" : ""}`} style={{ left: `${(x(at) / W) * 100}%` }}>
            <div className="muted">{when(at)}</div>
            {players.map((n, p) => (
              <div key={p}>
                <i className={`recap-key recap-player-${p % 8}`} aria-hidden /> <strong>{chart.players[p][at]}</strong> {n}
              </div>
            ))}
          </div>
        )}
      </div>
      <details className="small">
        <summary>Show the numbers</summary>
        <table>
          <thead>
            <tr>
              <th scope="col">After</th>
              {players.map((n, p) => (
                <th key={p} scope="col">
                  {n}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {chart.players[0].map((_, t) => (
              <tr key={t}>
                <th scope="row">{when(t)}</th>
                {players.map((_, p) => (
                  <td key={p}>{chart.players[p][t]}</td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </details>
    </div>
  );
}
