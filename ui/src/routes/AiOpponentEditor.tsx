// AI Opponents: the editor for one computer opponent. Each section edits a
// part of its settings; the panel on the right shows the plan in words and
// any problems (from the core, so it reads the game exactly as a match
// would). Changes are kept until Save.
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Navigate, useNavigate, useParams } from "react-router-dom";
import { api, errorMessage } from "../api/client";
import type { Card, Deck, SetupItem, SetupSnapshot } from "../api/types";
import { ConfirmDialog, Notice, PageHeader } from "../components/ui";
import { BossEditor } from "../opponents/BossEditor";
import { uniqueName } from "../scenarios/model";
import {
  AFTER_LAST,
  GOAL_TYPES,
  IF_MISSED,
  STYLE_SLIDERS,
  TALK_TRIGGERS,
  TALK_WHO,
  TARGETS,
  WEIGHTS,
  WIN_INTENTS,
  newGoal,
  newTrigger,
  tidy,
  type CardFilter,
  type CustomGoal,
  type GoalKind,
  type GoalTarget,
  type Handicap,
  type OpponentData,
  type OpponentPreview,
  type QuickCheckReport,
  type StagedGoal,
  type TalkRule,
  type TalkTrigger,
  type TalkWho,
} from "../opponents/model";
import { AI_LEVELS } from "../table/computer";
import { useApp } from "../state/AppContext";
import { useUnsaved } from "../studio/unsaved";

type Opponent = SetupItem<OpponentData>;

function Part({ title, help, children, open = false }: { title: string; help?: string; children: ReactNode; open?: boolean }) {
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

/** Watch a match, play against it, or run a quick check (on the saved opponent). */
function TryItOut({ id, projectId, data, decks, others, dirty }: { id: string; projectId: string; data: OpponentData; decks: Deck[]; others: Opponent[]; dirty: boolean }) {
  const navigate = useNavigate();
  const always = data.deck?.type === "always" ? data.deck.deckId : null;
  const firstDeck = decks[0]?.id ?? "";
  const [against, setAgainst] = useState("easy");
  const [itsDeck, setItsDeck] = useState(always ?? data.suggestedDeckId ?? firstDeck);
  const [otherDeck, setOtherDeck] = useState(decks.find((d) => d.id !== (always ?? data.suggestedDeckId))?.id ?? firstDeck);
  const [report, setReport] = useState<QuickCheckReport | null>(null);
  const [running, setRunning] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const deckOk = (x: string) => decks.some((d) => d.id === x);
  const ready = !dirty && deckOk(otherDeck) && (!!always || deckOk(itsDeck));
  const mine = always ?? itsDeck;

  // The match is played in the format of its deck.
  const format = decks.find((d) => d.id === mine)?.formatId;
  function watch() {
    localStorage.setItem(`bench-setup:${projectId}`, JSON.stringify({ deckIds: [otherDeck, mine], seed: "", firstPlayer: "", allowInvalid: true, computer: [against, `opp:${id}`], ...(format ? { format } : {}) }));
    navigate("/bench?watch=1");
  }
  function play() {
    let saved: Record<string, unknown> = {};
    try {
      saved = JSON.parse(localStorage.getItem(`table-setup:${projectId}`) ?? "{}") as Record<string, unknown>;
    } catch {
      saved = {};
    }
    localStorage.setItem(`table-setup:${projectId}`, JSON.stringify({ ...saved, deckIds: [otherDeck, mine], computer: `opp:${id}`, mode: "hotseat", format: format ?? "" }));
    navigate("/game?start=1");
  }
  async function quick() {
    setRunning(true);
    setError(null);
    setReport(null);
    try {
      setReport(await api.quickCheckAiOpponent({ opponentId: id, opponentDeckId: always ? undefined : itsDeck, against, againstDeckId: otherDeck, games: 10 }));
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setRunning(false);
    }
  }
  const pct = (n: number, of: number) => `${n} of ${of}`;

  return (
    <section className="panel stack tight" aria-label="Try it out">
      <strong>Try it out</strong>
      {decks.length === 0 ? (
        <small className="muted">Make a deck in the Deck Builder first.</small>
      ) : (
        <>
          {!always && (
            <label>
              Its deck
              <select aria-label="Its deck for trying out" value={itsDeck} onChange={(e) => setItsDeck(e.target.value)}>
                {decks.map((d) => (
                  <option key={d.id} value={d.id}>
                    {d.name}
                  </option>
                ))}
              </select>
            </label>
          )}
          <label>
            The other side's deck (yours, or its opponent's)
            <select aria-label="Other side's deck" value={otherDeck} onChange={(e) => setOtherDeck(e.target.value)}>
              {decks.map((d) => (
                <option key={d.id} value={d.id}>
                  {d.name}
                </option>
              ))}
            </select>
          </label>
          <label>
            Against (Watch a match and Quick check)
            <select aria-label="Against" value={against} onChange={(e) => setAgainst(e.target.value)}>
              {AI_LEVELS.map((l) => (
                <option key={l.id} value={l.id}>
                  Computer ({l.name})
                </option>
              ))}
              {others.map((o) => (
                <option key={o.id} value={`opp:${o.id}`}>
                  {o.name}
                </option>
              ))}
            </select>
          </label>
          <div className="row wrap">
            <button disabled={!ready} onClick={watch} title="A test bench match of it against the computer, with the thinking panel open">
              Watch a match
            </button>
            <button disabled={!ready} onClick={play} title="A normal match against it in Game Studio">
              Play against it
            </button>
            <button disabled={!ready || running} onClick={() => void quick()} title="10 fast matches in the background">
              {running ? "Checking…" : "Quick check"}
            </button>
          </div>
          {dirty && <small className="muted">Save your changes first.</small>}
          {running && <small className="muted" role="status">Playing 10 fast matches. This can take a minute.</small>}
          {error && <Notice kind="error">{error}</Notice>}
          {report && (
            <div className="stack tight" aria-label="Quick check results">
              <span>
                Against {report.against}: <strong>{report.wins}</strong> won, {report.losses} lost
                {report.draws ? `, ${report.draws} drawn` : ""}
                {report.unfinished ? `, ${report.unfinished} unfinished` : ""} of {report.games}. Matches lasted {report.averageRounds.toFixed(1)} rounds on average.
              </span>
              {(report.goals.length > 0 || report.checkpoints.length > 0) && (
                <table className="opponent-checkpoints">
                  <thead>
                    <tr>
                      <th>Goal</th>
                      <th>Met</th>
                    </tr>
                  </thead>
                  <tbody>
                    {[...report.goals, ...report.checkpoints].map((g, i) => (
                      <tr key={i} className={g.met === 0 ? "danger-text" : undefined}>
                        <td>{g.label}</td>
                        <td>{pct(g.met, report.games)}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              )}
              {[...report.goals, ...report.checkpoints].some((g) => g.met === 0) && <small className="muted">A goal it never met may need cards its deck doesn't have, or a lower target.</small>}
              {report.problems.map((p, i) => (
                <Notice key={i} kind="warning">
                  {p}
                </Notice>
              ))}
            </div>
          )}
        </>
      )}
    </section>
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

/** "Base skill" when a setting is left alone, else a link that resets it. */
function Reset({ set, onReset, label }: { set: boolean; onReset: () => void; label: string }) {
  return set ? (
    <button type="button" className="link small" aria-label={`Reset ${label} to base skill`} onClick={onReset}>
      Reset to base skill
    </button>
  ) : (
    <small className="muted">From the base skill</small>
  );
}

/** Cards picked by type, element, keyword, or one by one. Empty means none. */
function FilterEditor({ label, value, onChange, snap, cards }: { label: string; value: CardFilter | undefined; onChange: (f: CardFilter) => void; snap: SetupSnapshot; cards: Card[] }) {
  const f = value ?? {};
  const toggle = (key: "cardTypeIds" | "elementIds" | "keywordIds", id: string) => {
    const cur = f[key] ?? [];
    onChange({ ...f, [key]: cur.includes(id) ? cur.filter((x) => x !== id) : [...cur, id] });
  };
  const group = (title: string, key: "cardTypeIds" | "elementIds" | "keywordIds", items: { id: string; name: string }[]) =>
    items.length > 0 && (
      <div className="opponent-chips" role="group" aria-label={`${label}: ${title}`}>
        <small className="muted">{title}</small>
        {items.map((it) => (
          <label key={it.id} className="check chip">
            <input type="checkbox" checked={(f[key] ?? []).includes(it.id)} onChange={() => toggle(key, it.id)} />
            {it.name}
          </label>
        ))}
      </div>
    );
  const named = f.cardIds ?? [];
  return (
    <div className="stack tight">
      {group("Card types", "cardTypeIds", snap.cardTypes)}
      {group("Elements", "elementIds", snap.elements)}
      {group("Keywords", "keywordIds", snap.keywords)}
      <div className="opponent-chips" role="group" aria-label={`${label}: cards`}>
        <small className="muted">Cards</small>
        {named.map((id) => (
          <span key={id} className="badge">
            {cards.find((c) => c.id === id)?.name ?? "(missing card)"}{" "}
            <button type="button" className="link" aria-label={`Remove ${cards.find((c) => c.id === id)?.name ?? "card"}`} onClick={() => onChange({ ...f, cardIds: named.filter((x) => x !== id) })}>
              ×
            </button>
          </span>
        ))}
        <select aria-label={`${label}: add a card`} value="" onChange={(e) => e.target.value && onChange({ ...f, cardIds: [...named, e.target.value] })}>
          <option value="">Add a card…</option>
          {cards
            .filter((c) => !named.includes(c.id))
            .map((c) => (
              <option key={c.id} value={c.id}>
                {c.name}
              </option>
            ))}
        </select>
      </div>
    </div>
  );
}

export function AiOpponentEditor() {
  const { id } = useParams();
  const { project } = useApp();
  const navigate = useNavigate();
  const [snap, setSnap] = useState<SetupSnapshot | null>(null);
  const [decks, setDecks] = useState<Deck[]>([]);
  const [cards, setCards] = useState<Card[]>([]);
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
      const [s, d, c] = await Promise.all([api.getSetup(), api.listDecks(), api.listCards({})]);
      setSnap(s);
      setDecks(d);
      setCards([...c].sort((a, b) => a.name.localeCompare(b.name)));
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
  useUnsaved(dirty);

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

  async function saveAsNew() {
    if (!data || !saved || !snap) return;
    setBusy(true);
    setError(null);
    setMessage(null);
    try {
      const wanted = name.trim() === saved.name ? `${saved.name} (copy)` : name.trim();
      const out = await api.saveSetupItem("aiOpponent", { id: null, name: uniqueName(wanted, snap.aiOpponents.map((o) => o.name)), data: tidy(data) });
      navigate(`/opponents/${out.id}`);
      setMessage(`Saved as "${out.name}". You are editing the new one now.`);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }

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

  const style = data.style ?? {};
  const setStyle = (patch: Partial<typeof style>) => set({ style: { ...style, ...patch } });
  const thinking = data.thinking ?? {};
  const setThinking = (patch: Partial<typeof thinking>) => set({ thinking: { ...thinking, ...patch } });
  const opening = data.opening ?? {};
  const setOpening = (patch: Partial<typeof opening>) => set({ opening: { ...opening, ...patch } });
  const responses = data.responses ?? {};
  const setResponses = (patch: Partial<typeof responses>) => set({ responses: { ...responses, ...patch } });
  const prefs = data.cards ?? {};
  const setPrefs = (patch: Partial<typeof prefs>) => set({ cards: { ...prefs, ...patch } });
  const pacing = data.pacing ?? {};
  const setPacing = (patch: Partial<typeof pacing>) => set({ pacing: { ...pacing, ...patch } });
  const talk = data.talk ?? [];
  const setTalk = (i: number, r: TalkRule) => set({ talk: talk.map((x, j) => (j === i ? r : x)) });

  function talkBlock(r: TalkRule, i: number) {
    const label = `Talk rule ${i + 1}`;
    const w = r.when;
    const setWhen = (patch: Partial<TalkTrigger>) => setTalk(i, { ...r, when: { ...w, ...patch } as TalkTrigger });
    return (
      <div key={i} className="opponent-staged stack tight" aria-label={label}>
        <div className="row wrap">
          <label>
            When
            <select aria-label={`${label} when`} value={w.type} onChange={(e) => setTalk(i, { ...r, when: newTrigger(e.target.value as TalkTrigger["type"], firstResource, firstZone) })}>
              {TALK_TRIGGERS.map((t) => (
                <option key={t.id} value={t.id}>
                  {t.label}
                </option>
              ))}
            </select>
          </label>
          {"whose" in w && (
            <label>
              Whose
              <select aria-label={`${label} whose`} value={w.whose ?? "anyone"} onChange={(e) => setWhen({ whose: e.target.value as TalkWho })}>
                {TALK_WHO.map((t) => (
                  <option key={t.id} value={t.id}>
                    {t.label}
                  </option>
                ))}
              </select>
            </label>
          )}
          {w.type === "cardMoved" && (
            <label>
              Zone
              <select aria-label={`${label} zone`} value={w.zoneId} onChange={(e) => setWhen({ zoneId: e.target.value })}>
                {zones.map((z) => (
                  <option key={z.id} value={z.id}>
                    {z.name}
                  </option>
                ))}
              </select>
            </label>
          )}
          {w.type === "statCrosses" && (
            <>
              <label>
                Stat
                <select aria-label={`${label} stat`} value={w.resourceId} onChange={(e) => setWhen({ resourceId: e.target.value })}>
                  {resources.map((x) => (
                    <option key={x.id} value={x.id}>
                      {x.name}
                    </option>
                  ))}
                </select>
              </label>
              <label>
                Goes
                <select aria-label={`${label} direction`} value={w.below ? "below" : "above"} onChange={(e) => setWhen({ below: e.target.value === "below" })}>
                  <option value="below">down to or below</option>
                  <option value="above">up to or above</option>
                </select>
              </label>
              <Num label={`${label} value`} value={w.value} onChange={(n) => setWhen({ value: n ?? 0 })} />
            </>
          )}
          <label>
            Chance ({Math.round((r.chance ?? 1) * 100)}%)
            <input type="range" aria-label={`${label} chance`} min={0} max={1} step={0.05} value={r.chance ?? 1} onChange={(e) => setTalk(i, { ...r, chance: Number(e.target.value) })} />
          </label>
          <label>
            Wait turns before speaking again
            <Num label={`${label} cooldown`} value={r.cooldownTurns} min={0} max={100} onChange={(n) => setTalk(i, { ...r, cooldownTurns: n || undefined })} />
          </label>
          <button className="danger-text" onClick={() => set({ talk: talk.filter((_, j) => j !== i) })}>
            Remove talk rule
          </button>
        </div>
        {"cards" in w || w.type === "cardPlayed" || w.type === "cardDestroyed" || w.type === "cardMoved" ? (
          <details>
            <summary className="small">Only these cards (none picked: any card)</summary>
            <FilterEditor label={`${label} cards`} value={(w as { cards?: CardFilter }).cards} snap={snap!} cards={cards} onChange={(f) => setWhen({ cards: f } as Partial<TalkTrigger>)} />
          </details>
        ) : null}
        <small className="muted">Lines (one is picked at random)</small>
        {r.lines.map((line, k) => (
          <div key={k} className="row">
            <input className="grow" aria-label={`${label} line ${k + 1}`} maxLength={200} value={line} onChange={(e) => setTalk(i, { ...r, lines: r.lines.map((x, j) => (j === k ? e.target.value : x)) })} placeholder="What it says" />
            <button className="danger-text" disabled={r.lines.length === 1} aria-label={`Remove ${label.toLowerCase()} line ${k + 1}`} onClick={() => setTalk(i, { ...r, lines: r.lines.filter((_, j) => j !== k) })}>
              Remove
            </button>
          </div>
        ))}
        <div>
          <button disabled={r.lines.length >= 10} onClick={() => setTalk(i, { ...r, lines: [...r.lines, ""] })}>
            Add line
          </button>
        </div>
      </div>
    );
  }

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
            <button disabled={readOnly || busy || !name.trim()} title="Keep this opponent as it was saved, and put what you see into a new one" onClick={() => void saveAsNew()}>
              Save as new
            </button>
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
          <Part title="Identity" open>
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
            <label className="check">
              <input type="checkbox" checked={!!data.freeplay} onChange={(e) => set({ freeplay: e.target.checked || undefined })} />
              Can be fought from Play, under Against the computer
            </label>
            {data.freeplay && <p className="small muted">{data.deck?.type === "always" ? "It brings its own deck." : "It has no deck of its own, so the player picks one for it. Give it one below, under Deck."}</p>}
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

          <Part title="Winning" open help="What it does about the game's win and loss conditions.">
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

          <Part title="Goals" open help="The goals it reads from your rules, and goals of its own.">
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

          <Part title="Play style" help="How it weighs its options. Anything left alone comes from the base skill.">
            {STYLE_SLIDERS.map((sl) => {
              const v = style[sl.key];
              const mid = (sl.min + sl.max) / 2;
              return (
                <div key={sl.key} className="opponent-slider">
                  <label title={sl.help}>
                    {sl.label}
                    <input type="range" aria-label={sl.label} min={sl.min} max={sl.max} step={0.1} value={v ?? mid} className={v === undefined ? "unset" : ""} onChange={(e) => setStyle({ [sl.key]: Number(e.target.value) })} />
                  </label>
                  <div className="row opponent-slider-ends">
                    <small className="muted">{sl.low}</small>
                    <Reset set={v !== undefined} label={sl.label} onReset={() => setStyle({ [sl.key]: undefined })} />
                    <small className="muted">{sl.high}</small>
                  </div>
                </div>
              );
            })}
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

          <Part title="Thinking" help="How hard it thinks. More thinking plays better but takes longer.">
            <div className="row wrap">
              <label>
                Look-ahead (its own moves planned in a row, 1 to 5)
                <Num label="Look-ahead" value={thinking.lookAhead} min={1} max={5} onChange={(n) => setThinking({ lookAhead: n })} />
                <Reset set={thinking.lookAhead !== undefined} label="look-ahead" onReset={() => setThinking({ lookAhead: undefined })} />
              </label>
              <label>
                Moves compared at each step (1 to 8)
                <Num label="Moves compared" value={thinking.movesCompared} min={1} max={8} onChange={(n) => setThinking({ movesCompared: n })} />
                <Reset set={thinking.movesCompared !== undefined} label="moves compared" onReset={() => setThinking({ movesCompared: undefined })} />
              </label>
              <label>
                Thinks about your reply
                <select aria-label="Thinks about your reply" value={thinking.reply ?? ""} onChange={(e) => setThinking({ reply: (e.target.value || undefined) as typeof thinking.reply })}>
                  <option value="">As the base skill does</option>
                  <option value="off">Off</option>
                  <option value="simple">Simple</option>
                  <option value="full">Full (plans for your best answer)</option>
                </select>
              </label>
              <label>
                Most seconds per move (1 to 30)
                <Num label="Most seconds per move" value={thinking.timeLimitSecs} min={1} max={30} onChange={(n) => setThinking({ timeLimitSecs: n })} />
                <Reset set={thinking.timeLimitSecs !== undefined} label="time limit" onReset={() => setThinking({ timeLimitSecs: undefined })} />
              </label>
            </div>
          </Part>

          <Part title="Opening hand" help="Whether it takes a mulligan, and what a hand worth keeping looks like.">
            <label>
              Mulligan
              <select aria-label="Mulligan" value={data.mulligan ?? ""} onChange={(e) => set({ mulligan: (e.target.value || undefined) as OpponentData["mulligan"] })}>
                <option value="">As the base skill does</option>
                <option value="never">Never</option>
                <option value="whenBad">When the hand is bad</option>
                <option value="picky">Picky (up to two)</option>
              </select>
            </label>
            <div className="row wrap">
              <label>
                Cards that cost nothing (such as lands): at least
                <Num label="Free cards at least" value={opening.freeMin} min={0} max={20} onChange={(n) => setOpening({ freeMin: n })} />
              </label>
              <label>
                at most
                <Num label="Free cards at most" value={opening.freeMax} min={0} max={20} onChange={(n) => setOpening({ freeMax: n })} />
              </label>
            </div>
            <strong className="small">Always keep a hand with</strong>
            <FilterEditor label="Keep cards" value={{ cardIds: opening.keepCards }} snap={snap} cards={cards} onChange={(f) => setOpening({ keepCards: f.cardIds })} />
          </Part>

          <Part title="Responses" help="Cards it can play during your turn, in games with responses.">
            <label>
              Uses response cards
              <select aria-label="Uses response cards" value={responses.uses ?? ""} onChange={(e) => setResponses({ uses: (e.target.value || undefined) as typeof responses.uses })}>
                <option value="">Whenever worthwhile (base skill)</option>
                <option value="never">Never</option>
                <option value="whenGood">Only when clearly good</option>
                <option value="worthwhile">Whenever worthwhile</option>
              </select>
            </label>
            <label>
              Holds cards back for your turn ({responses.holdBack === undefined ? "base skill" : `${Math.round(responses.holdBack * 100)}%`})
              <input type="range" aria-label="Holds cards back" min={0} max={1} step={0.05} value={responses.holdBack ?? 0.5} onChange={(e) => setResponses({ holdBack: Number(e.target.value) })} />
            </label>
            <Reset set={responses.holdBack !== undefined} label="holding back" onReset={() => setResponses({ holdBack: undefined })} />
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

          <Part title="Boss battle" help="Makes it a boss: its own amount of Health or another resource, and phases that change the fight as it falls." open={!!data.boss}>
            <BossEditor value={data.boss} snap={snap} cards={cards} disabled={readOnly} onChange={(boss) => set({ boss })} />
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
          <Part title="Card preferences" help="Cards it likes and dislikes.">
            <strong className="small">Favorite cards (played more eagerly and kept on the table)</strong>
            <FilterEditor label="Favorite cards" value={prefs.favorite} snap={snap} cards={cards} onChange={(f) => setPrefs({ favorite: f })} />
            <strong className="small">Avoided cards (played only when nothing else is reasonable)</strong>
            <FilterEditor label="Avoided cards" value={prefs.avoid} snap={snap} cards={cards} onChange={(f) => setPrefs({ avoid: f })} />
            <label className="check">
              <input type="checkbox" checked={!!prefs.neverPlayAvoided} onChange={(e) => setPrefs({ neverPlayAvoided: e.target.checked })} />
              Never play avoided cards at all
            </label>
          </Part>

          <Part title="Pacing and talk" help="How it looks at the table: never how it plays.">
            <label>
              Pause between moves
              <select aria-label="Pause between moves" value={pacing.pace ?? ""} onChange={(e) => setPacing({ pace: (e.target.value || undefined) as typeof pacing.pace, pauseMs: e.target.value === "custom" ? (pacing.pauseMs ?? 1500) : undefined })}>
                <option value="">Normal</option>
                <option value="fast">Fast</option>
                <option value="slow">Slow</option>
                <option value="custom">Custom</option>
              </select>
            </label>
            {pacing.pace === "custom" && (
              <label>
                Milliseconds between moves (100 to 10,000)
                <Num label="Milliseconds between moves" value={pacing.pauseMs} min={100} max={10000} step={100} onChange={(n) => setPacing({ pauseMs: n })} />
              </label>
            )}
            <strong className="small">Talk lines</strong>
            {talk.length === 0 && <small className="muted">None: it plays in silence. Add a rule to give it lines to say when something happens.</small>}
            {talk.map(talkBlock)}
            <div>
              <button onClick={() => set({ talk: [...talk, { when: { type: "matchStarts" }, lines: [""], chance: 1 }] })}>Add talk rule</button>
            </div>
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
          <TryItOut id={id!} projectId={project.summary.id} data={data} decks={decks} others={(snap.aiOpponents as Opponent[]).filter((o) => o.id !== id)} dirty={dirty} />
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
