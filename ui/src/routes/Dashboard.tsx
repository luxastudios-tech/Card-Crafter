// The dashboard: how the open game is coming along, on one page. It only
// reads: progress, cards without artwork, elements against costs, what needs
// attention and what was worked on last.
import { useEffect, useMemo, useState, type ReactNode } from "react";
import { Link, Navigate } from "react-router-dom";
import { api, errorMessage } from "../api/client";
import type { Card, Deck, SetupSnapshot } from "../api/types";
import { Notice, PageHeader, Section, formatDate } from "../components/ui";
import { useApp } from "../state/AppContext";
import { studioApi, type BoardColumn, type CardNotes, type ProjectHealth, type Trouble } from "../studio/api";
import { artReport, balance, counted, recentWork, type Balance } from "../studio/dashboard";
import { PLANS_KEY, fillPlan, planCards, readPlans, type SetPlan } from "../studio/setPlan";
import { termFor } from "../table/terms";
import { CURVE_CAP, DeckStatsPanel } from "./DeckStats";

/** Lines shown of a long list until "Show all". */
const FIRST = 8;

const count = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

export function Dashboard() {
  const { project } = useApp();
  const [snap, setSnap] = useState<SetupSnapshot | null>(null);
  const [cards, setCards] = useState<Card[]>([]);
  const [decks, setDecks] = useState<Deck[]>([]);
  const [notes, setNotes] = useState<Record<string, CardNotes>>({});
  const [columns, setColumns] = useState<BoardColumn[]>([]);
  const [plans, setPlans] = useState<SetPlan[]>([]);
  const [health, setHealth] = useState<ProjectHealth | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [setId, setSetId] = useState("");
  /** null until chosen: on while there are only demo cards. */
  const [demoPicked, setDemoPicked] = useState<boolean | null>(null);

  useEffect(() => {
    if (!project) return;
    let stale = false;
    const fail = (e: unknown) => !stale && setError(errorMessage(e));
    Promise.all([api.getSetup(), api.listCards({}), api.listDecks()]).then(([s, c, d]) => {
      if (stale) return;
      setSnap(s);
      setCards(c);
      setDecks(d);
    }, fail);
    studioApi.cardNotes().then((n) => !stale && setNotes(n ?? {}), fail);
    studioApi.board().then((b) => !stale && setColumns(b ?? []), fail);
    studioApi.document(PLANS_KEY).then((p) => !stale && setPlans(readPlans(p)), fail);
    studioApi.health().then((h) => !stale && setHealth(h), fail);
    return () => {
      stale = true;
    };
  }, [project]);

  const hasDemo = cards.some((c) => c.isDemo);
  const demo = demoPicked ?? !cards.some((c) => !c.isDemo);
  const shown = useMemo(() => (snap ? counted(cards, snap, setId, demo) : []), [cards, snap, setId, demo]);
  const art = useMemo(() => (snap ? artReport(shown, snap) : null), [shown, snap]);
  const grid = useMemo(() => (snap ? balance(shown, snap) : null), [shown, snap]);
  const recent = useMemo(() => (snap ? recentWork(cards, decks, snap) : []), [cards, decks, snap]);
  const fills = useMemo(() => (snap ? plans.map((p) => ({ plan: p, fill: fillPlan(p, planCards(p, cards, snap, notes), snap) })) : []), [plans, cards, snap, notes]);
  const byId = useMemo(() => new Map(cards.map((c) => [c.id, c])), [cards]);

  if (!project) return <Navigate to="/projects" replace />;
  if (!snap || !art || !grid) return error ? <Notice kind="error">{error}</Notice> : <p className="muted">Loading…</p>;

  const ownDecks = decks.filter((d) => demo || !d.isDemo);
  const todos = shown.flatMap((c) => (notes[c.id]?.todos ?? []).filter((t) => !t.done).map((t) => ({ card: c, text: t.text })));
  const known = new Set(columns.map((c) => c.id));
  const perStatus = [...columns, { id: "", name: "No status" }].map((c) => ({
    ...c,
    n: shown.filter((x) => {
      const s = notes[x.id]?.status;
      return c.id ? s === c.id : !s || !known.has(s);
    }).length,
  }));
  const onBoard = shown.length - perStatus[perStatus.length - 1].n;
  const trouble = health ? health.cards.length + health.decks.length + health.missingFiles.length + snap.problems.length : null;
  const withArt = art.withField - art.missing.length;

  return (
    <>
      <PageHeader
        title="Dashboard"
        subtitle={`How ${project.summary.name} is coming along.`}
        actions={
          <>
            {hasDemo && (
              <label className="check">
                <input type="checkbox" checked={demo} onChange={(e) => setDemoPicked(e.target.checked)} /> Count demo cards
              </label>
            )}
            {snap.cardSets.length > 0 && (
              <select aria-label="Cards of" value={setId} onChange={(e) => setSetId(e.target.value)}>
                <option value="">All cards</option>
                {snap.cardSets.map((s) => (
                  <option key={s.id} value={s.id}>
                    {termFor(snap.rules.terms, "cardSet")}: {s.name}
                  </option>
                ))}
              </select>
            )}
          </>
        }
      />
      {error && <Notice kind="error">{error}</Notice>}
      <ul className="dash-tiles" aria-label="At a glance">
        <Tile n={shown.length} label={shown.length === 1 ? "card" : "cards"} />
        <Tile n={art.withField ? `${Math.floor((withArt / art.withField) * 100)}%` : "–"} label={art.withField ? `have artwork (${withArt} of ${art.withField})` : "no artwork fields"} />
        <Tile n={ownDecks.length} label={ownDecks.length === 1 ? "deck" : "decks"} />
        <Tile n={todos.length} label={todos.length === 1 ? "open to-do" : "open to-dos"} />
        <Tile n={trouble ?? "…"} label={trouble === 1 ? "thing needs attention" : "things need attention"} />
      </ul>

      <div className="dash-grid">
        <div className="dash-column">
          <Section title="Progress" actions={<Link to="/cards">Status board</Link>}>
            {shown.length === 0 ? (
              <p className="muted">No cards yet.</p>
            ) : onBoard === 0 ? (
              <p className="muted">No card has a status yet. Give cards one on the status board in Cards to follow them from idea to done.</p>
            ) : (
              <ul className="plain-list" aria-label="Cards by status">
                {perStatus.map((s) => (
                  <Meter key={s.id || "none"} name={s.name} n={s.n} of={shown.length} />
                ))}
              </ul>
            )}
            {fills.length > 0 && (
              <>
                <h3>Set plans</h3>
                <ul className="plain-list" aria-label="Set plans">
                  {fills.map(({ plan, fill }) => (
                    <Meter key={plan.id} name={plan.name} n={fill.have} of={fill.want} to="/set-plan" />
                  ))}
                </ul>
              </>
            )}
            {todos.length > 0 && (
              <>
                <h3>To-dos</h3>
                <Lines
                  label="Open to-dos"
                  lines={todos.map((t, i) => (
                    <li key={`${t.card.id}:${i}`}>
                      <Link to={`/cards/${t.card.id}`}>{t.card.name}</Link>: {t.text}
                    </li>
                  ))}
                />
              </>
            )}
          </Section>
          <Section title="Balance">
            <BalanceTable data={grid} />
            <DeckStatsPanel entries={shown.map((c) => ({ cardId: c.id, count: 1 }))} cards={byId} snap={snap} title="Costs, elements and card types" />
          </Section>
        </div>
        <div className="dash-column">
          <Section title="Needs attention">
            {!health ? (
              <p className="muted">{error ? "This could not be checked." : "Checking…"}</p>
            ) : trouble === 0 ? (
              <p>✓ Nothing. Every card fits the game setup, every deck follows its rules and no artwork file is missing.</p>
            ) : (
              <>
                {snap.problems.length > 0 && (
                  <>
                    <h3>Game setup</h3>
                    <Lines
                      label="Setup problems"
                      lines={snap.problems.map((p, i) => (
                        <li key={i}>
                          <Link to="/setup">{p.source}</Link>: {p.message}
                        </li>
                      ))}
                    />
                  </>
                )}
                <Troubles title="Cards" items={health.cards} to="/cards/" />
                <Troubles title="Decks" items={health.decks} to="/decks/" />
                {health.missingFiles.length > 0 && (
                  <>
                    <h3>Missing files</h3>
                    <Lines
                      label="Missing files"
                      lines={health.missingFiles.map((f) => (
                        <li key={f} className="mono small">
                          {f}
                        </li>
                      ))}
                    />
                    <p className="muted small">
                      These pictures, sounds or fonts are no longer in the project's folder. Put them back, or remove them under <Link to="/project">Current project</Link>.
                    </p>
                  </>
                )}
              </>
            )}
          </Section>
          <Section title="Missing art">
            {art.withField === 0 ? (
              <p className="muted">None of these cards has a picture field.</p>
            ) : art.missing.length === 0 ? (
              <p>✓ Every card has artwork.</p>
            ) : (
              <>
                <p>{count(art.missing.length, "card has", "cards have")} no artwork yet.</p>
                <CardLinks cards={art.missing} />
              </>
            )}
          </Section>
          <Section title="Recent work">
            {recent.length === 0 ? (
              <p className="muted">Nothing changed yet.</p>
            ) : (
              <ul className="dash-list" aria-label="Recent work">
                {recent.map((r) => (
                  <li key={r.key} className="row">
                    <span className="grow">
                      <Link to={r.to}>{r.name}</Link> <span className="muted small">{r.kind}</span>
                    </span>
                    <span className="muted small">
                      {r.made ? "made" : "changed"} {formatDate(r.at)}
                    </span>
                  </li>
                ))}
              </ul>
            )}
          </Section>
        </div>
      </div>
    </>
  );
}

function Tile({ n, label }: { n: ReactNode; label: string }) {
  return (
    <li>
      <strong>{n}</strong>
      <span className="muted small">{label}</span>
    </li>
  );
}

function Meter({ name, n, of, to }: { name: string; n: number; of: number; to?: string }) {
  const share = of > 0 ? Math.min(100, (n / of) * 100) : 0;
  return (
    <li className="deck-spread-row" title={`${name}: ${n} of ${of}`}>
      <span className="deck-spread-name">{to ? <Link to={to}>{name}</Link> : name}</span>
      <span className="deck-spread-track">
        <span className="deck-spread-bar" style={{ width: `${share}%`, background: "var(--accent)" }} />
      </span>
      <span className="deck-spread-num">
        {n} <span className="muted">of {of}</span>
      </span>
    </li>
  );
}

/** A list that starts short. */
function Lines({ lines, label }: { lines: ReactNode[]; label: string }) {
  const [all, setAll] = useState(false);
  return (
    <>
      <ul className="dash-list" aria-label={label}>
        {all ? lines : lines.slice(0, FIRST)}
      </ul>
      {!all && lines.length > FIRST && (
        <button type="button" className="link" onClick={() => setAll(true)}>
          Show all {lines.length}
        </button>
      )}
    </>
  );
}

function Troubles({ title, items, to }: { title: string; items: Trouble[]; to: string }) {
  if (items.length === 0) return null;
  return (
    <>
      <h3>{title}</h3>
      <Lines
        label={`${title} that need attention`}
        lines={items.map((x) => (
          <li key={x.id}>
            <Link to={`${to}${x.id}`}>{x.name}</Link>: {x.problems[0]}
            {x.problems.length > 1 && <span className="muted"> and {x.problems.length - 1} more</span>}
          </li>
        ))}
      />
    </>
  );
}

function CardLinks({ cards }: { cards: Card[] }) {
  const [all, setAll] = useState(false);
  const first = 24;
  return (
    <>
      <ul className="dash-chips" aria-label="Cards without artwork">
        {(all ? cards : cards.slice(0, first)).map((c) => (
          <li key={c.id}>
            <Link to={`/cards/${c.id}`}>{c.name}</Link>
          </li>
        ))}
      </ul>
      {!all && cards.length > first && (
        <button type="button" className="link" onClick={() => setAll(true)}>
          Show all {cards.length}
        </button>
      )}
    </>
  );
}

function BalanceTable({ data }: { data: Balance }) {
  if (data.rows.every((r) => r.total === 0)) return <p className="muted">No cards with a cost yet.</p>;
  const costs = Array.from({ length: data.maxCost + 1 }, (_, i) => i);
  const costLabel = (c: number) => (c === CURVE_CAP ? `${c}+` : String(c));
  return (
    <>
      <div className="dash-scroll">
        <table className="dash-heat" aria-label="Cards by element and cost">
          <thead>
            <tr>
              <th scope="col" className="muted">
                Cost
              </th>
              {costs.map((c) => (
                <th key={c} scope="col">
                  {costLabel(c)}
                </th>
              ))}
              <th scope="col" className="muted">
                All
              </th>
            </tr>
          </thead>
          <tbody>
            {data.rows.map((r) => (
              <tr key={r.id}>
                <th scope="row">
                  <span className="dash-swatch" style={{ background: r.color ?? "transparent" }} />
                  {r.name}
                </th>
                {r.counts.map((n, c) => (
                  <td
                    key={c}
                    className={n === 0 ? "gap" : undefined}
                    title={`${r.name}, cost ${costLabel(c)}: ${count(n, "card")}`}
                    // One hue, light to dark; it stops where the number stays easy to read.
                    style={n === 0 ? undefined : { background: `color-mix(in srgb, var(--accent) ${Math.round(8 + (n / data.peak) * 37)}%, var(--panel))` }}
                  >
                    {n}
                  </td>
                ))}
                <td className="total">
                  <strong>{r.total}</strong>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <p className="muted small">
        Darker means more cards.{data.uncosted > 0 && ` ${count(data.uncosted, "card has", "cards have")} no cost field and ${data.uncosted === 1 ? "is" : "are"} left out.`} A card with several elements counts for each of them.
      </p>
    </>
  );
}
