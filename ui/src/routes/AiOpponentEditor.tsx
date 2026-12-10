// AI Opponents: the editor for one computer opponent. Each section edits a
// part of its settings; the panel on the right shows the plan in words and
// any problems (from the core, so it reads the game exactly as a match
// would). Changes are kept until Save.
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Navigate, useNavigate, useParams } from "react-router-dom";
import { api, errorMessage } from "../api/client";
import type { Deck, SetupItem, SetupSnapshot } from "../api/types";
import { ConfirmDialog, Notice, PageHeader } from "../components/ui";
import {
  AFTER_LAST,
  GOAL_TYPES,
  IF_MISSED,
  TARGETS,
  WEIGHTS,
  WIN_INTENTS,
  newGoal,
  tidy,
  type CustomGoal,
  type GoalKind,
  type GoalTarget,
  type Handicap,
  type OpponentData,
  type OpponentPreview,
  type StagedGoal,
} from "../opponents/model";
import { AI_LEVELS } from "../table/computer";
import { useApp } from "../state/AppContext";

type Opponent = SetupItem<OpponentData>;

function Part({ title, help, children, open = true }: { title: string; help?: string; children: ReactNode; open?: boolean }) {
  return (
    <details className="panel opponent-part" open={open}>
      <summary>
        <strong>{title}</strong>
      </summary>
      {help && <small className="muted">{help}</small>}
      {children}
    </details>
  );
}

function WeightSelect({ value, onChange, label }: { value: number | undefined; onChange: (n: number) => void; label: string }) {
  const v = value ?? 1;
  const known = WEIGHTS.some((w) => w.value === v);
  return (
    <select aria-label={label} value={v} onChange={(e) => onChange(Number(e.target.value))}>
      {!known && <option value={v}>{v}</option>}
      {WEIGHTS.map((w) => (
        <option key={w.value} value={w.value}>
          {w.label}
        </option>
      ))}
    </select>
  );
}

function Num({ value, onChange, label, min, max, step }: { value: number | undefined; onChange: (n: number | undefined) => void; label: string; min?: number; max?: number; step?: number }) {
  return (
    <input
      type="number"
      aria-label={label}
      value={value ?? ""}
      min={min}
      max={max}
      step={step}
      onChange={(e) => onChange(e.target.value === "" ? undefined : Number(e.target.value))}
    />
  );
}

const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

export function AiOpponentEditor() {
  const { id } = useParams();
  const { project } = useApp();
  const navigate = useNavigate();
  const [snap, setSnap] = useState<SetupSnapshot | null>(null);
  const [decks, setDecks] = useState<Deck[]>([]);
  const [saved, setSaved] = useState<{ name: string; data: OpponentData } | null>(null);
  const [name, setName] = useState("");
  const [data, setData] = useState<OpponentData | null>(null);
  const [preview, setPreview] = useState<OpponentPreview | null>(null);
  const [previewError, setPreviewError] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [leaving, setLeaving] = useState(false);

  const load = useCallback(async () => {
    try {
      const [s, d] = await Promise.all([api.getSetup(), api.listDecks()]);
      setSnap(s);
      setDecks(d);
      const o = (s.aiOpponents as Opponent[]).find((x) => x.id === id);
      if (o) {
        setSaved({ name: o.name, data: o.data });
        setName(o.name);
        setData(o.data);
      }
    } catch (e) {
      setError(errorMessage(e));
    }
  }, [id]);
  useEffect(() => {
    if (project) void load();
  }, [project, load]);

  const dirty = saved !== null && data !== null && (name !== saved.name || !same(tidy(data), tidy(saved.data)));

  useEffect(() => {
    if (!dirty) return;
    const warn = (e: BeforeUnloadEvent) => {
      e.preventDefault();
      e.returnValue = "";
    };
    window.addEventListener("beforeunload", warn);
    return () => window.removeEventListener("beforeunload", warn);
  }, [dirty]);

  // The live summary: ask the core again shortly after each change.
  const seq = useRef(0);
  useEffect(() => {
    if (!data) return;
    const n = ++seq.current;
    const t = setTimeout(() => {
      api
        .previewAiOpponent(name, tidy(data))
        .then((p) => {
          if (n === seq.current) {
            setPreview(p);
            setPreviewError(null);
          }
        })
        .catch((e) => n === seq.current && setPreviewError(errorMessage(e)));
    }, 250);
    return () => clearTimeout(t);
  }, [name, data]);

  const resources = useMemo(() => snap?.resources ?? [], [snap]);
  const poolElements = useMemo(() => (snap?.elements ?? []).filter((e) => e.data.pool), [snap]);
  const zones = snap?.rules.zones ?? [];

  if (!project) return <Navigate to="/projects" replace />;
  if (!snap) return error ? <Notice kind="error">{error}</Notice> : <p className="muted">Loading…</p>;
  if (!data || !saved) {
    return (
      <>
        <PageHeader title="AI Opponents" />
        <Notice kind="error">This computer opponent no longer exists.</Notice>
        <button onClick={() => navigate("/opponents")}>Back to AI Opponents</button>
      </>
    );
  }
  const readOnly = project.readOnly;
  const set = (patch: Partial<OpponentData>) => setData({ ...data, ...patch });
  const firstResource = resources[0]?.id ?? "";
  const firstZone = zones.find((z) => z.role === "play")?.id ?? zones[0]?.id ?? "";

  async function save() {
    if (!data || !id) return;
    setBusy(true);
    setError(null);
    setMessage(null);
    try {
      const clean = tidy(data);
      await api.saveSetupItem("aiOpponent", { id, name: name.trim(), data: clean });
      setSaved({ name: name.trim(), data: clean });
      setName(name.trim());
      setData(clean);
      setMessage("Saved.");
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }

  // ---- goals
  const goals = data.goals ?? [];
  const setGoal = (i: number, g: CustomGoal) => set({ goals: goals.map((x, j) => (j === i ? g : x)) });
  const ruleTweak = (key: string) => data.ruleGoals?.find((t) => t.key === key);
  const setRule = (key: string, patch: { weight?: number; off?: boolean }) => {
    const rest = (data.ruleGoals ?? []).filter((t) => t.key !== key);
    const cur = ruleTweak(key) ?? { key };
    set({ ruleGoals: [...rest, { ...cur, ...patch }] });
  };

  // ---- staged goals
  const staged = data.staged ?? [];
  const setStaged = (i: number, g: StagedGoal) => set({ staged: staged.map((x, j) => (j === i ? g : x)) });

  // ---- handicap
  const h: Handicap = data.handicap ?? {};
  const setH = (patch: Partial<Handicap>) => set({ handicap: { ...h, ...patch } });
  const setHMap = (key: "start" | "perTurn" | "startPools" | "perTurnPools", rid: string, n: number | undefined) =>
    setH({ [key]: { ...(h[key] ?? {}), [rid]: n ?? 0 } });

  const mistakes = data.mistakes ?? { on: data.base === "easy" };
  const setMistakes = (patch: Partial<typeof mistakes>) => set({ mistakes: { ...mistakes, ...patch } });

  const deck = data.deck ?? { type: "playerChooses" as const };

  function goalRow(g: CustomGoal, i: number) {
    const label = `Goal ${i + 1}`;
    const kind = g.type;
    const change = (k: Partial<GoalKind> & Partial<CustomGoal>) => setGoal(i, { ...g, ...k } as CustomGoal);
    return (
      <li key={i} className="opponent-goal">
        {kind === "condition" ? (
          <span className="grow">A goal on a rules condition (edited in the file; kept as it is).</span>
        ) : (
          <>
            <select
              aria-label={`${label} type`}
              value={kind}
              onChange={(e) => {
                const fresh = newGoal(e.target.value as GoalKind["type"], firstResource, firstZone);
                setGoal(i, { ...fresh, target: g.target, weight: g.weight, fromRound: g.fromRound, toRound: g.toRound });
              }}
            >
              {GOAL_TYPES.map((t) => (
                <option key={t.id} value={t.id}>
                  {t.label}
                </option>
              ))}
            </select>
            <select aria-label={`${label} for`} value={g.target ?? "me"} onChange={(e) => change({ target: e.target.value as GoalTarget })}>
              {TARGETS.map((t) => (
                <option key={t.id} value={t.id}>
                  {t.label}
                </option>
              ))}
            </select>
            {"resourceId" in g && (
              <select aria-label={`${label} resource`} value={g.resourceId} onChange={(e) => change({ resourceId: e.target.value })}>
                {resources.map((r) => (
                  <option key={r.id} value={r.id}>
                    {r.name}
                  </option>
                ))}
              </select>
            )}
            {"zoneId" in g && (
              <select aria-label={`${label} zone`} value={g.zoneId} onChange={(e) => change({ zoneId: e.target.value })}>
                {zones.map((z) => (
                  <option key={z.id} value={z.id}>
                    {z.name}
                  </option>
                ))}
              </select>
            )}
            {"value" in g && <Num label={`${label} value`} value={g.value} onChange={(n) => change({ value: n ?? 0 })} />}
            {"margin" in g && <Num label={`${label} margin`} value={g.margin} min={0} onChange={(n) => change({ margin: n ?? 0 })} />}
            {"count" in g && <Num label={`${label} cards`} value={g.count} min={0} onChange={(n) => change({ count: n ?? 0 })} />}
            {kind === "control" && "zoneId" in g && (
              <select
                aria-label={`${label} card type`}
                value={(g as { cards?: { cardTypeIds?: string[] } }).cards?.cardTypeIds?.[0] ?? ""}
                onChange={(e) => change({ cards: e.target.value ? { cardTypeIds: [e.target.value] } : undefined } as Partial<GoalKind>)}
              >
                <option value="">Any card</option>
                {snap!.cardTypes.map((t) => (
                  <option key={t.id} value={t.id}>
                    {t.name}
                  </option>
                ))}
              </select>
            )}
            <WeightSelect label={`${label} importance`} value={g.weight} onChange={(n) => change({ weight: n })} />
            <span className="muted small">rounds</span>
            <Num label={`${label} from round`} value={g.fromRound} min={1} onChange={(n) => change({ fromRound: n })} />
            <span className="muted small">to</span>
            <Num label={`${label} to round`} value={g.toRound} min={1} onChange={(n) => change({ toRound: n })} />
          </>
        )}
        <button className="danger-text" aria-label={`Remove ${label.toLowerCase()}`} onClick={() => set({ goals: goals.filter((_, j) => j !== i) })}>
          Remove
        </button>
      </li>
    );
  }

  function stagedBlock(g: StagedGoal, i: number) {
    const label = `Staged goal ${i + 1}`;
    const cps = g.checkpoints;
    return (
      <div key={i} className="opponent-staged stack tight" aria-label={label}>
        <div className="row wrap">
          <label>
            Resource
            <select aria-label={`${label} resource`} value={g.resourceId} onChange={(e) => setStaged(i, { ...g, resourceId: e.target.value })}>
              {resources.map((r) => (
                <option key={r.id} value={r.id}>
                  {r.name}
                </option>
              ))}
            </select>
          </label>
          <label>
            Whose
            <select aria-label={`${label} for`} value={g.target ?? "me"} onChange={(e) => setStaged(i, { ...g, target: e.target.value as GoalTarget })}>
              {TARGETS.map((t) => (
                <option key={t.id} value={t.id}>
                  {t.label}
                </option>
              ))}
            </select>
          </label>
          <label>
            Count
            <select aria-label={`${label} count`} value={g.count ?? "rounds"} onChange={(e) => setStaged(i, { ...g, count: e.target.value as StagedGoal["count"] })}>
              <option value="rounds">Rounds</option>
              <option value="ownTurns">Its own turns</option>
            </select>
          </label>
          <button className="danger-text" onClick={() => set({ staged: staged.filter((_, j) => j !== i) })}>
            Remove staged goal
          </button>
        </div>
        <table className="opponent-checkpoints">
          <thead>
            <tr>
              <th>By {g.count === "ownTurns" ? "turn" : "round"}</th>
              <th>Reach</th>
              <th />
            </tr>
          </thead>
          <tbody>
            {cps.map((c, k) => (
              <tr key={k}>
                <td>
                  <Num
                    label={`${label} checkpoint ${k + 1} round`}
                    value={c.round}
                    min={1}
                    onChange={(n) => setStaged(i, { ...g, checkpoints: cps.map((x, j) => (j === k ? { ...x, round: n ?? 1 } : x)) })}
                  />
                </td>
                <td>
                  <Num
                    label={`${label} checkpoint ${k + 1} value`}
                    value={c.value}
                    onChange={(n) => setStaged(i, { ...g, checkpoints: cps.map((x, j) => (j === k ? { ...x, value: n ?? 0 } : x)) })}
                  />
                </td>
                <td>
                  <button
                    className="danger-text"
                    disabled={cps.length === 1}
                    aria-label={`Remove checkpoint ${k + 1}`}
                    onClick={() => setStaged(i, { ...g, checkpoints: cps.filter((_, j) => j !== k) })}
                  >
                    Remove
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
        <div>
          <button
            onClick={() => {
              const last = cps[cps.length - 1];
              setStaged(i, { ...g, checkpoints: [...cps, { round: (last?.round ?? 0) + 5, value: last?.value ?? 0 }] });
            }}
          >
            Add checkpoint
          </button>
        </div>
        <div className="row wrap">
          <label>
            If a checkpoint is missed
            <select aria-label={`${label} if missed`} value={g.ifMissed ?? "moveOn"} onChange={(e) => setStaged(i, { ...g, ifMissed: e.target.value as StagedGoal["ifMissed"] })}>
              {IF_MISSED.map((t) => (
                <option key={t.id} value={t.id}>
                  {t.label}
                </option>
              ))}
            </select>
          </label>
          <label>
            After the last checkpoint
            <select aria-label={`${label} after last`} value={g.afterLast ?? "hold"} onChange={(e) => setStaged(i, { ...g, afterLast: e.target.value as StagedGoal["afterLast"] })}>
              {AFTER_LAST.map((t) => (
                <option key={t.id} value={t.id}>
                  {t.label}
                </option>
              ))}
            </select>
          </label>
        </div>
      </div>
    );
  }

  return (
    <>
      <PageHeader
        title={name || saved.name}
        subtitle="A computer opponent. Settings you leave alone come from its base skill."
        actions={
          <div className="row">
            {dirty && <span className="muted small">Unsaved changes</span>}
            <button onClick={() => (dirty ? setLeaving(true) : navigate("/opponents"))}>Back to AI Opponents</button>
            <button className="primary" disabled={readOnly || busy || !dirty || !name.trim()} onClick={() => void save()}>
              Save
            </button>
          </div>
        }
      />
      {error && (
        <Notice kind="error" onDismiss={() => setError(null)}>
          {error}
        </Notice>
      )}
      {message && !dirty && <Notice kind="success">{message}</Notice>}
      <div className="opponent-editor">
        <div className="stack">
          <Part title="Identity">
            <label>
              Name
              <input aria-label="Name" value={name} maxLength={60} onChange={(e) => setName(e.target.value)} />
            </label>
            <label>
              Description
              <textarea aria-label="Description" rows={2} value={data.description ?? ""} onChange={(e) => set({ description: e.target.value })} placeholder="What players see when they pick it" />
            </label>
            <label className="check">
              <input type="checkbox" checked={!!data.hidden} onChange={(e) => set({ hidden: e.target.checked })} />
              Hide from players (only the test bench lists it)
            </label>
          </Part>

          <Part title="Base skill" help="Where every setting you don't change comes from.">
            <div className="stack tight" role="radiogroup" aria-label="Base skill">
              {AI_LEVELS.map((l) => (
                <label key={l.id} className="check">
                  <input type="radio" name="base" checked={(data.base ?? "normal") === l.id} onChange={() => set({ base: l.id })} />
                  <span>
                    <strong>{l.name}</strong> <small className="muted">{l.help}</small>
                  </span>
                </label>
              ))}
            </div>
          </Part>

          <Part title="Winning" help="What it does about the game's win and loss conditions.">
            <div className="stack tight" role="radiogroup" aria-label="Winning">
              {WIN_INTENTS.map((w) => (
                <label key={w.id} className="check">
                  <input type="radio" name="win" checked={(data.win ?? "playToWin") === w.id} onChange={() => set({ win: w.id })} />
                  <span>
                    <strong>{w.label}</strong> <small className="muted">{w.help}</small>
                  </span>
                </label>
              ))}
            </div>
            <label className="check">
              <input type="checkbox" checked={data.avoidLosing ?? true} onChange={(e) => set({ avoidLosing: e.target.checked })} />
              Avoid losing (defend against the other player's win)
            </label>
            <label>
              How much the game's win matters next to its own goals
              <WeightSelect label="Win importance" value={data.winWeight} onChange={(n) => set({ winWeight: n })} />
            </label>
          </Part>

          <Part title="Goals" help="The goals it reads from your rules, and goals of its own.">
            {preview && preview.ruleGoals.length > 0 && (
              <>
                <strong className="small">From the rules</strong>
                <ul className="opponent-goals">
                  {preview.ruleGoals.map((r) => {
                    const t = ruleTweak(r.key);
                    return (
                      <li key={r.key} className="opponent-goal">
                        <span className="grow">{r.label}</span>
                        <WeightSelect label={`${r.label} importance`} value={t?.weight} onChange={(n) => setRule(r.key, { weight: n })} />
                        <label className="check">
                          <input type="checkbox" checked={!!t?.off} onChange={(e) => setRule(r.key, { off: e.target.checked })} />
                          Off
                        </label>
                      </li>
                    );
                  })}
                </ul>
              </>
            )}
            <strong className="small">Its own</strong>
            {goals.length === 0 && <small className="muted">None yet. A goal such as "Reach 30 Health" makes it play for that.</small>}
            <ul className="opponent-goals">{goals.map(goalRow)}</ul>
            <div>
              <button disabled={!firstResource && !firstZone} onClick={() => set({ goals: [...goals, newGoal(firstResource ? "reach" : "control", firstResource, firstZone)] })}>
                Add goal
              </button>
            </div>
          </Part>

          <Part title="Staged goals" help="Targets that rise over the match, such as 30 Health by round 5, then 100 by round 20.">
            {staged.map(stagedBlock)}
            <div>
              <button
                disabled={!firstResource}
                onClick={() => set({ staged: [...staged, { resourceId: firstResource, target: "me", checkpoints: [{ round: 5, value: 30 }], ifMissed: "moveOn", afterLast: "hold", count: "rounds" }] })}
              >
                Add staged goal
              </button>
            </div>
          </Part>

          <Part title="Mistakes" help="Lets it pick a weaker move now and then, so it feels less perfect.">
            <label className="check">
              <input type="checkbox" checked={mistakes.on} onChange={(e) => setMistakes({ on: e.target.checked })} />
              Makes mistakes
            </label>
            {mistakes.on && (
              <>
                <label>
                  How often ({Math.round((mistakes.rate ?? 0.2) * 100)}% of moves)
                  <input type="range" aria-label="How often" min={0} max={1} step={0.05} value={mistakes.rate ?? 0.2} onChange={(e) => setMistakes({ rate: Number(e.target.value) })} />
                </label>
                <label>
                  How big ({Math.round((mistakes.size ?? 0.3) * 100)}%: from a slightly weaker move to any move)
                  <input type="range" aria-label="How big" min={0} max={1} step={0.05} value={mistakes.size ?? 0.3} onChange={(e) => setMistakes({ size: Number(e.target.value) })} />
                </label>
                <label className="check">
                  <input type="checkbox" checked={!!mistakes.fewerWhenLosing} onChange={(e) => setMistakes({ fewerWhenLosing: e.target.checked })} />
                  Fewer mistakes when it is losing
                </label>
                <label className="check">
                  <input type="checkbox" checked={mistakes.neverBlunderTheGame ?? true} onChange={(e) => setMistakes({ neverBlunderTheGame: e.target.checked })} />
                  Never a mistake that throws the game away
                </label>
              </>
            )}
          </Part>

          <Part title="Handicaps" help="Extra resources or cards for it, at the start of the match and each of its turns.">
            {resources.length > 0 && (
              <table className="opponent-handicap">
                <thead>
                  <tr>
                    <th />
                    <th>At the start</th>
                    <th>Each turn</th>
                  </tr>
                </thead>
                <tbody>
                  {resources.map((r) => (
                    <tr key={r.id}>
                      <td>{r.name}</td>
                      <td>
                        <Num label={`${r.name} at the start`} value={h.start?.[r.id]} onChange={(n) => setHMap("start", r.id, n)} />
                      </td>
                      <td>
                        <Num label={`${r.name} each turn`} value={h.perTurn?.[r.id]} onChange={(n) => setHMap("perTurn", r.id, n)} />
                      </td>
                    </tr>
                  ))}
                  {poolElements.map((e) => (
                    <tr key={e.id}>
                      <td>{e.name} in the pool</td>
                      <td>
                        <Num label={`${e.name} pool at the start`} value={h.startPools?.[e.id]} onChange={(n) => setHMap("startPools", e.id, n)} />
                      </td>
                      <td>
                        <Num label={`${e.name} pool each turn`} value={h.perTurnPools?.[e.id]} onChange={(n) => setHMap("perTurnPools", e.id, n)} />
                      </td>
                    </tr>
                  ))}
                  <tr>
                    <td>Cards</td>
                    <td>
                      <Num label="Extra cards at the start" value={h.startCards} min={0} onChange={(n) => setH({ startCards: n })} />
                    </td>
                    <td>
                      <Num label="Extra cards each turn" value={h.cardsPerTurn} min={0} onChange={(n) => setH({ cardsPerTurn: n })} />
                    </td>
                  </tr>
                </tbody>
              </table>
            )}
            <label>
              Each-turn bonuses start from round
              <Num label="Bonuses from round" value={h.fromRound} min={1} onChange={(n) => setH({ fromRound: n })} />
            </label>
          </Part>

          <Part title="Deck" help="Which deck it plays.">
            <div className="stack tight" role="radiogroup" aria-label="Deck">
              <label className="check">
                <input type="radio" name="deck" checked={deck.type === "playerChooses"} onChange={() => set({ deck: { type: "playerChooses" } })} />
                Let the player choose its deck
              </label>
              <label className="check">
                <input type="radio" name="deck" disabled={decks.length === 0} checked={deck.type === "always"} onChange={() => set({ deck: { type: "always", deckId: decks[0]?.id ?? "" } })} />
                Always play this deck
              </label>
            </div>
            {deck.type === "always" ? (
              <select aria-label="Its deck" value={deck.deckId} onChange={(e) => set({ deck: { type: "always", deckId: e.target.value } })}>
                {!decks.some((d) => d.id === deck.deckId) && <option value={deck.deckId}>(missing deck)</option>}
                {decks.map((d) => (
                  <option key={d.id} value={d.id}>
                    {d.name}
                  </option>
                ))}
              </select>
            ) : (
              <label>
                Suggested deck (picked first for the player)
                <select aria-label="Suggested deck" value={data.suggestedDeckId ?? ""} onChange={(e) => set({ suggestedDeckId: e.target.value || undefined })}>
                  <option value="">None</option>
                  {data.suggestedDeckId && !decks.some((d) => d.id === data.suggestedDeckId) && <option value={data.suggestedDeckId}>(missing deck)</option>}
                  {decks.map((d) => (
                    <option key={d.id} value={d.id}>
                      {d.name}
                    </option>
                  ))}
                </select>
              </label>
            )}
            {decks.length === 0 && <small className="muted">Make a deck in the Deck Builder to give it one of its own.</small>}
          </Part>
        </div>

        <aside className="panel opponent-summary" aria-label="Summary">
          <strong>How it plays</strong>
          {previewError && <Notice kind="error">{previewError}</Notice>}
          {preview ? (
            <ul className="stack tight">
              {preview.summary.map((s, i) => (
                <li key={i}>{s}</li>
              ))}
            </ul>
          ) : (
            !previewError && <p className="muted">Reading the game…</p>
          )}
          {preview && preview.warnings.length > 0 && (
            <div className="stack tight" aria-label="Warnings">
              <strong>Check these</strong>
              {preview.warnings.map((w, i) => (
                <Notice key={i} kind="warning">
                  {w}
                </Notice>
              ))}
            </div>
          )}
        </aside>
      </div>
      {leaving && (
        <ConfirmDialog
          title="Leave without saving?"
          message={<p>Your changes to this opponent will be lost.</p>}
          confirmLabel="Leave"
          danger
          onConfirm={() => navigate("/opponents")}
          onCancel={() => setLeaving(false)}
        />
      )}
    </>
  );
}
