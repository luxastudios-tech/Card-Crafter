// The card generator: a recipe (rules) on the left, a preview of the cards
// it makes on the right. Nothing is saved until "Create cards"; a batch can
// be undone from the list at the bottom. See docs/card-generator.md.
import { useEffect, useMemo, useState, type ReactNode } from "react";
import { Link, Navigate } from "react-router-dom";
import { api, errorMessage } from "../api/client";
import { dialogs } from "../api/dialogs";
import type {
  Ability,
  Card,
  GenAbilityRule,
  GenBatch,
  GeneratedCard,
  GenPreview,
  GenRange,
  GenStatRole,
  GenWeighted,
  Recipe,
  RecipeItem,
  SetupSnapshot,
} from "../api/types";
import { ConfirmDialog, Notice, PageHeader } from "../components/ui";
import { AbilityListEditor } from "../effects/AbilityEditor";
import { describeAbility } from "../effects/describe";
import { useEffectLibrary } from "../effects/library";
import { CardFace } from "../render/CardFace";
import { useApp } from "../state/AppContext";

const DEFAULT_VARIETY = { roles: true, triggers: true, targets: true, spread: true };
const ROLE_LABELS: Record<string, string> = {
  balanced: "Balanced",
  aggressive: "Aggressive",
  defender: "Defender",
  utility: "Utility",
  value: "Value",
  finisher: "Finisher",
};

type Tab = "basics" | "elements" | "keywords" | "abilities" | "stats" | "power" | "names";
const TABS: { id: Tab; label: string }[] = [
  { id: "basics", label: "Basics" },
  { id: "elements", label: "Elements" },
  { id: "keywords", label: "Keywords" },
  { id: "abilities", label: "Abilities" },
  { id: "stats", label: "Stats and cost" },
  { id: "power", label: "Power and rarity" },
  { id: "names", label: "Names and tags" },
];

export const PATTERN_LABELS: Record<string, string> = {
  damage: "Deal damage",
  heal: "Heal",
  draw: "Draw cards",
  discard: "Opponent discards",
  buff: "Buff your side",
  gain: "Gain a resource",
  destroy: "Destroy",
  sacrificeDraw: "Sacrifice for cards",
  sacrificeCost: "Sacrifice as a cost",
  deathDamage: "Death trigger",
};
const PATTERN_HELP: Record<string, string> = {
  damage: "When played, deal N damage to an enemy card or the enemy player. 1.75 points per damage.",
  heal: "When played, gain N of the players' life resource. 1 point per point.",
  draw: "When played, draw N cards. 2.5 points per card.",
  discard: "When played, your opponent discards N cards at random. 3 points per card.",
  buff: "When played, your other cards get +N to a stat this turn. 1 point per point.",
  gain: "When played, gain N of a resource. 0.75 points per point.",
  destroy: "When played, destroy an enemy card with N or less of a stat. 1.5 + 1 point per N.",
  sacrificeDraw: "Sacrifice one of your cards, then draw N cards. Reward minus 1.5 points.",
  sacrificeCost: "Once per turn: sacrifice another card to deal N damage to the enemy player. Reward minus 2 points.",
  deathDamage: "When this is destroyed, deal N damage to the enemy player. 1.4 points per damage.",
};
const SLIDER_LABELS: Record<number, string> = {
  [-3]: "Much weaker (-30%)",
  [-2]: "Weaker (-20%)",
  [-1]: "A little weaker (-10%)",
  0: "Same as your cards",
  1: "A little stronger (+10%)",
  2: "Stronger (+20%)",
  3: "Much stronger (+30%)",
};

const nameIn = (list: { id: string; name: string }[] | undefined, id: string | null | undefined) => list?.find((x) => x.id === id)?.name ?? "";

/** A card object the shared renderer can draw. */
export function asCard(g: GeneratedCard, i: number): Card {
  return {
    id: `generated-${i}`,
    cardTypeId: g.cardTypeId,
    name: g.name,
    isDemo: false,
    values: g.values,
    parked: {},
    deletedAt: null,
    createdAt: "",
    updatedAt: "",
    templateId: null,
    templateVersion: null,
    layout: {},
  };
}

function Num({ label, value, onChange, min, max, step, disabled, title }: { label: string; value: number; onChange: (n: number) => void; min?: number; max?: number; step?: number; disabled?: boolean; title?: string }) {
  return (
    <label title={title}>
      {label}
      <input
        type="number"
        className="narrow"
        value={Number.isFinite(value) ? value : 0}
        min={min}
        max={max}
        step={step ?? 1}
        disabled={disabled}
        onChange={(e) => {
          const n = Number(e.target.value);
          if (!Number.isNaN(n)) onChange(n);
        }}
      />
    </label>
  );
}

function RangeInput({ label, value, onChange, min = 0, max = 99 }: { label: string; value: GenRange; onChange: (r: GenRange) => void; min?: number; max?: number }) {
  return (
    <fieldset className="inline-range">
      <legend>{label}</legend>
      <input type="number" className="narrow" aria-label={`${label} from`} value={value.min} min={min} max={max} onChange={(e) => onChange({ ...value, min: Number(e.target.value) || 0 })} />
      <span aria-hidden> to </span>
      <input type="number" className="narrow" aria-label={`${label} to`} value={value.max} min={min} max={max} onChange={(e) => onChange({ ...value, max: Number(e.target.value) || 0 })} />
    </fieldset>
  );
}

/** Pick several items; none picked means "any". */
function MultiPick({ label, items, value, onChange, none = "Any" }: { label: string; items: { id: string; name: string }[]; value: string[]; onChange: (v: string[]) => void; none?: string }) {
  const shown = value.length === 0 ? none : value.map((id) => nameIn(items, id)).filter(Boolean).join(", ");
  return (
    <details className="multi-pick">
      <summary aria-label={`${label}: ${shown}`}>
        {label}: {shown}
      </summary>
      <div className="stack small">
        {items.map((i) => (
          <label key={i.id} className="checkbox">
            <input type="checkbox" checked={value.includes(i.id)} onChange={(e) => onChange(e.target.checked ? [...value, i.id] : value.filter((x) => x !== i.id))} />
            {i.name}
          </label>
        ))}
      </div>
    </details>
  );
}

/** Rows of setup items, each with a share (and optionally a bonus). */
function WeightTable({ label, items, value, onChange, bonus, unit = "Weight" }: { label: string; items: { id: string; name: string }[]; value: GenWeighted[]; onChange: (v: GenWeighted[]) => void; bonus?: boolean; unit?: string }) {
  const weightOf = (id: string) => value.find((w) => w.id === id);
  const total = value.reduce((s, w) => s + Math.max(0, w.weight), 0);
  const set = (id: string, patch: Partial<GenWeighted> | null) => {
    const has = weightOf(id);
    if (patch === null) return onChange(value.filter((w) => w.id !== id));
    if (has) return onChange(value.map((w) => (w.id === id ? { ...w, ...patch } : w)));
    onChange([...value, { id, weight: 1, bonus: 0, ...patch }]);
  };
  return (
    <table className="table compact" aria-label={label}>
      <thead>
        <tr>
          <th>{label}</th>
          <th>Use</th>
          <th>{unit}</th>
          <th>Share</th>
          {bonus && <th title="Extra power points for cards of this rarity">Extra power</th>}
        </tr>
      </thead>
      <tbody>
        {items.map((i) => {
          const w = weightOf(i.id);
          return (
            <tr key={i.id}>
              <td>{i.name}</td>
              <td>
                <input type="checkbox" aria-label={`Use ${i.name}`} checked={!!w && w.weight > 0} onChange={(e) => set(i.id, e.target.checked ? { weight: w?.weight || 1 } : null)} />
              </td>
              <td>
                <input type="number" className="narrow" aria-label={`${i.name} ${unit.toLowerCase()}`} min={0} value={w?.weight ?? 0} onChange={(e) => set(i.id, { weight: Math.max(0, Number(e.target.value) || 0) })} />
              </td>
              <td className="muted small">{w && total > 0 ? `${Math.round((w.weight / total) * 100)}%` : "—"}</td>
              {bonus && (
                <td>
                  <input
                    type="number"
                    className="narrow"
                    aria-label={`${i.name} extra power percent`}
                    step={5}
                    value={Math.round((w?.bonus ?? 0) * 100)}
                    disabled={!w}
                    onChange={(e) => set(i.id, { bonus: (Number(e.target.value) || 0) / 100 })}
                  />
                  %
                </td>
              )}
            </tr>
          );
        })}
      </tbody>
    </table>
  );
}

export function CardGenerator() {
  const { project } = useApp();
  const lib = useEffectLibrary();
  const [snap, setSnap] = useState<SetupSnapshot | null>(null);
  const [recipe, setRecipe] = useState<Recipe | null>(null);
  const [recipeId, setRecipeId] = useState<string | null>(null);
  const [saved, setSaved] = useState<RecipeItem[]>([]);
  const [batches, setBatches] = useState<GenBatch[]>([]);
  const [tab, setTab] = useState<Tab>("basics");
  const [preview, setPreview] = useState<GenPreview | null>(null);
  const [locked, setLocked] = useState<Set<number>>(new Set());
  const [open, setOpen] = useState<number | null>(null);
  const [seedText, setSeedText] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<ReactNode>(null);
  const [undo, setUndo] = useState<GenBatch | null>(null);
  const [undoEdited, setUndoEdited] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);

  const reloadLists = () => {
    api.generatorRecipes().then(setSaved, (e) => setError(errorMessage(e)));
    api.generatorBatches().then(setBatches, (e) => setError(errorMessage(e)));
  };

  useEffect(() => {
    if (!project) return;
    Promise.all([api.getSetup(), api.generatorDefaultRecipe()]).then(
      ([s, r]) => {
        setSnap(s);
        setRecipe(r);
      },
      (e) => setError(errorMessage(e)),
    );
    reloadLists();
  }, [project]);

  const ctx = useMemo(() => (snap ? { snap, library: lib.effects } : null), [snap, lib.effects]);

  if (!project) return <Navigate to="/projects" replace />;
  const readOnly = project.readOnly;
  if (!snap || !recipe)
    return (
      <>
        <PageHeader title="Generate cards" />
        {error ? <Notice kind="error">{error}</Notice> : <p className="muted">Loading…</p>}
      </>
    );

  const set = (patch: Partial<Recipe>) => setRecipe({ ...recipe, ...patch });
  const variety = recipe.variety ?? DEFAULT_VARIETY;
  const numberFields = (() => {
    const seen = new Map<string, string>();
    snap.cardTypes.forEach((t) => t.data.fields.forEach((f) => f.kind === "number" && !seen.has(f.id) && seen.set(f.id, f.label)));
    return [...seen.entries()].map(([id, name]) => ({ id, name }));
  })();
  const fieldLabel = (key: string) => numberFields.find((f) => f.id === key)?.name ?? key;
  const tagFields = (() => {
    const seen = new Map<string, string>();
    snap.cardTypes.forEach((t) => t.data.fields.forEach((f) => ["tags", "choice", "text"].includes(f.kind) && !seen.has(f.id) && seen.set(f.id, f.label)));
    return [...seen.entries()].map(([id, name]) => ({ id, name }));
  })();

  /** The recipe as sent: custom abilities carry their card text. */
  const outgoing = (): Recipe => ({
    ...recipe,
    abilities: recipe.abilities.map((a) =>
      a.pattern === "custom" && a.ability && ctx && !a.text?.trim() ? { ...a, text: a.ability.text?.trim() || describeAbility(a.ability, ctx) } : a,
    ),
  });

  async function runPreview(newSeed: boolean) {
    setBusy(true);
    setError(null);
    try {
      const typed = seedText.trim() === "" ? null : Number(seedText);
      const seed = newSeed || typed === null || Number.isNaN(typed) ? null : typed;
      const p = await api.generatorPreview(outgoing(), seed);
      if (preview && locked.size > 0) {
        // Locked cards stay where they are.
        const keep = new Map([...locked].filter((i) => i < preview.cards.length).map((i) => [i, preview.cards[i]]));
        p.cards = p.cards.map((c, i) => keep.get(i) ?? c);
        if (preview.cards.length > p.cards.length) locked.forEach((i) => i >= p.cards.length && locked.delete(i));
      } else setLocked(new Set());
      setPreview(p);
      setSeedText(String(p.seed));
      setOpen(null);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }

  async function reroll(i: number) {
    if (!preview) return;
    try {
      const c = preview.cards[i];
      const taken = preview.cards.filter((_, j) => j !== i).map((x) => x.name);
      const seed = Math.floor(Math.random() * 1_000_000_000);
      const n = await api.generatorReroll(outgoing(), c.slot, seed, taken);
      setPreview({ ...preview, cards: preview.cards.map((x, j) => (j === i ? n : x)) });
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  async function create() {
    if (!preview) return;
    const ok = preview.cards.filter((c) => c.problems.length === 0);
    if (ok.length === 0) return;
    setBusy(true);
    try {
      const r = await api.generatorCreate(recipe?.name || "Generated", preview.seed, ok);
      setNotice(
        <>
          Created {r.created} cards
          {r.skipped.length > 0 && <>, left out {r.skipped.length}: <span className="small">{r.skipped.join("; ")}</span></>}.{" "}
          <Link to={`/cards?batch=${r.batchId}`}>See them in Cards</Link>.
        </>,
      );
      setPreview(null);
      setLocked(new Set());
      reloadLists();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  }

  async function saveRecipe(asNew: boolean) {
    try {
      const item = await api.generatorSaveRecipe(asNew ? null : recipeId, outgoing());
      setRecipeId(item.id);
      setNotice(`Saved the recipe "${item.name}".`);
      reloadLists();
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  async function exportRecipe() {
    const dest = await dialogs.saveRecipe(`${recipe?.name || "recipe"}.cfrecipe`);
    if (!dest) return;
    try {
      await api.generatorExportRecipe(outgoing(), dest);
      setNotice(`Exported the recipe to ${dest}.`);
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  async function importRecipe() {
    const file = await dialogs.pickRecipe();
    if (!file) return;
    try {
      const r = await api.generatorImportRecipe(file);
      setRecipe(r.recipe);
      setRecipeId(null);
      setPreview(null);
      setNotice(
        r.missing.length > 0 ? `Opened the recipe. This project has no ${r.missing.join(", ")}, so those were left out. Save it to keep it.` : "Opened the recipe. Save it to keep it in this project.",
      );
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  async function undoBatch() {
    if (!undo) return;
    const b = undo;
    setUndo(null);
    try {
      const n = await api.generatorUndoBatch(b.batchId, undoEdited);
      setNotice(
        <>
          Moved {n} cards to the trash. <Link to="/cards/trash">Open the trash</Link> to restore them.
        </>,
      );
      reloadLists();
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  const updateAbility = (i: number, patch: Partial<GenAbilityRule>) => set({ abilities: recipe.abilities.map((a, j) => (j === i ? { ...a, ...patch } : a)) });
  const customRules = recipe.abilities.filter((a) => a.pattern === "custom");
  const simpleRules = recipe.abilities.map((a, i) => ({ a, i })).filter((x) => x.a.pattern !== "custom");

  const shown = preview?.cards ?? [];
  const creatable = shown.filter((c) => c.problems.length === 0).length;

  return (
    <>
      <PageHeader
        title="Generate cards"
        subtitle="Make a batch of playable cards, without artwork, from a set of rules."
        actions={
          <>
            <label>
              Recipe
              <select
                aria-label="Saved recipes"
                value={recipeId ?? ""}
                onChange={(e) => {
                  const item = saved.find((s) => s.id === e.target.value);
                  if (item) {
                    setRecipe(item.recipe);
                    setRecipeId(item.id);
                    setPreview(null);
                  } else {
                    setRecipeId(null);
                    api.generatorDefaultRecipe().then(setRecipe, (er) => setError(errorMessage(er)));
                  }
                }}
              >
                <option value="">New recipe</option>
                {saved.map((s) => (
                  <option key={s.id} value={s.id}>
                    {s.name}
                  </option>
                ))}
              </select>
            </label>
            <button onClick={() => void saveRecipe(false)} disabled={readOnly}>
              Save recipe
            </button>
            {recipeId && (
              <>
                <button onClick={() => void saveRecipe(true)} disabled={readOnly}>
                  Save as new
                </button>
                <button className="danger-text" onClick={() => setConfirmDelete(true)} disabled={readOnly}>
                  Delete recipe
                </button>
              </>
            )}
            <button onClick={() => void exportRecipe()}>Export recipe…</button>
            <button onClick={() => void importRecipe()}>Import recipe…</button>
          </>
        }
      />
      {error && (
        <Notice kind="error" onDismiss={() => setError(null)}>
          {error}
        </Notice>
      )}
      {notice && (
        <Notice kind="success" onDismiss={() => setNotice(null)}>
          {notice}
        </Notice>
      )}

      <div className="generator">
        <section className="panel generator-recipe" aria-label="Recipe">
          <div className="tabs" role="tablist" aria-label="Recipe sections">
            {TABS.map((t) => (
              <button key={t.id} type="button" role="tab" aria-selected={tab === t.id} className={tab === t.id ? "active" : ""} onClick={() => setTab(t.id)}>
                {t.label}
              </button>
            ))}
          </div>

          {tab === "basics" && (
            <div className="stack">
              <div className="row wrap">
                <label className="grow">
                  Recipe name
                  <input value={recipe.name} maxLength={60} onChange={(e) => set({ name: e.target.value })} />
                </label>
                <Num label="How many cards" value={recipe.count} min={1} max={500} onChange={(n) => set({ count: Math.min(500, Math.max(1, Math.round(n))) })} />
              </div>
              <WeightTable label="Card type" items={snap.cardTypes} value={recipe.cardTypes} onChange={(v) => set({ cardTypes: v })} />
              {snap.cardSets.length > 0 && (
                <label>
                  Put every card in a set
                  <select value={recipe.setId ?? ""} onChange={(e) => set({ setId: e.target.value || null })}>
                    <option value="">No set</option>
                    {snap.cardSets.map((s) => (
                      <option key={s.id} value={s.id}>
                        {s.name}
                      </option>
                    ))}
                  </select>
                </label>
              )}
              <fieldset>
                <legend>Variety</legend>
                {(
                  [
                    ["roles", "Give cards roles", "Each card with stats is aggressive, a defender, utility, value, a finisher or balanced, which shapes its stats, keywords and abilities."],
                    ["triggers", "Mix when abilities happen", "Cards that stay in play may act when they attack, at the start of your turn, once per turn on demand, when your cards enter play or when destroyed, not only when played."],
                    ["targets", "Mix what abilities aim at", "Damage may hit each enemy or any card; buffs may go to one card for good or to the card itself."],
                    ["spread", "Avoid repeats in a batch", "An ability, moment or keyword the batch already used is picked less often."],
                  ] as const
                ).map(([key, label, help]) => (
                  <label key={key} className="check">
                    <input
                      type="checkbox"
                      checked={variety[key]}
                      onChange={(e) => set({ variety: { ...variety, [key]: e.target.checked } })}
                    />
                    <span>
                      {label} <small className="muted">{help}</small>
                    </span>
                  </label>
                ))}
                <p className="muted small">Abilities that can happen again cost more points; the budget rules stay the same.</p>
              </fieldset>
              <label>
                Seed
                <input className="narrow-wide" value={seedText} placeholder="Random" onChange={(e) => setSeedText(e.target.value.replace(/[^0-9]/g, ""))} />
                <small className="muted">The same recipe and seed always make the same cards.</small>
              </label>
            </div>
          )}

          {tab === "elements" && (
            <div className="stack">
              <WeightTable label="Element" items={snap.elements} value={recipe.elements} onChange={(v) => set({ elements: v })} />
              <div className="row wrap">
                <Num label="No element (%)" value={recipe.colorlessShare} min={0} max={100} onChange={(n) => set({ colorlessShare: n })} title="Cards with no element, for types whose element is optional" />
                <Num label="Hybrids (%)" value={recipe.hybridShare} min={0} max={100} onChange={(n) => set({ hybridShare: n })} title="Cards with two or more elements, for types that allow several" />
                <label>
                  Most elements on a card
                  <select value={recipe.maxElements} onChange={(e) => set({ maxElements: Number(e.target.value) })}>
                    <option value={2}>2</option>
                    <option value={3}>3</option>
                  </select>
                </label>
              </div>
              <fieldset>
                <legend>Allowed combinations</legend>
                <p className="muted small">None listed: any combination of the elements above.</p>
                {recipe.hybridSets.map((set_, i) => (
                  <div key={i} className="row wrap">
                    <MultiPick label={`Combination ${i + 1}`} items={snap.elements} value={set_} none="Pick 2 or 3" onChange={(v) => set({ hybridSets: recipe.hybridSets.map((x, j) => (j === i ? v.slice(0, 3) : x)) })} />
                    <button className="link danger-text" onClick={() => set({ hybridSets: recipe.hybridSets.filter((_, j) => j !== i) })}>
                      Remove
                    </button>
                  </div>
                ))}
                <button onClick={() => set({ hybridSets: [...recipe.hybridSets, []] })}>Add combination</button>
              </fieldset>
            </div>
          )}

          {tab === "keywords" && (
            <div className="stack">
              <RangeInput label="Keywords per card" value={recipe.keywordsPerCard} max={10} onChange={(r) => set({ keywordsPerCard: r })} />
              {snap.keywords.length === 0 && <p className="muted">This game has no keywords yet.</p>}
              <table className="table compact" aria-label="Keywords">
                <thead>
                  <tr>
                    <th>Keyword</th>
                    <th>Use</th>
                    <th>Weight</th>
                    <th>Points</th>
                    <th>Value</th>
                    <th>Only on</th>
                  </tr>
                </thead>
                <tbody>
                  {snap.keywords.map((k) => {
                    const rule = recipe.keywords.find((r) => r.keywordId === k.id);
                    const takesValue = (k.data.parameters?.length ?? 0) > 0;
                    const upd = (patch: Partial<NonNullable<typeof rule>>) => set({ keywords: recipe.keywords.map((r) => (r.keywordId === k.id ? { ...r, ...patch } : r)) });
                    return (
                      <tr key={k.id}>
                        <td>{k.name}</td>
                        <td>
                          <input
                            type="checkbox"
                            aria-label={`Use ${k.name}`}
                            checked={!!rule}
                            onChange={(e) =>
                              set({
                                keywords: e.target.checked
                                  ? [...recipe.keywords, { keywordId: k.id, weight: 1, points: 1.5, pointsPerValue: takesValue ? 0.75 : 0, value: { min: 1, max: 2 }, cardTypeIds: [], elementIds: [] }]
                                  : recipe.keywords.filter((r) => r.keywordId !== k.id),
                              })
                            }
                          />
                        </td>
                        <td>{rule && <input type="number" className="narrow" aria-label={`${k.name} weight`} min={0} value={rule.weight} onChange={(e) => upd({ weight: Number(e.target.value) || 0 })} />}</td>
                        <td>
                          {rule && (
                            <>
                              <input type="number" className="narrow" aria-label={`${k.name} points`} step={0.25} value={rule.points} onChange={(e) => upd({ points: Number(e.target.value) || 0 })} />
                              {takesValue && (
                                <>
                                  {" "}+{" "}
                                  <input type="number" className="narrow" aria-label={`${k.name} points per value`} step={0.25} value={rule.pointsPerValue} onChange={(e) => upd({ pointsPerValue: Number(e.target.value) || 0 })} /> per value
                                </>
                              )}
                            </>
                          )}
                        </td>
                        <td>{rule && takesValue && <RangeInput label={`${k.name} value`} value={rule.value} onChange={(v) => upd({ value: v })} />}</td>
                        <td>
                          {rule && (
                            <>
                              <MultiPick label="Types" items={snap.cardTypes} value={rule.cardTypeIds} onChange={(v) => upd({ cardTypeIds: v })} />
                              <MultiPick label="Elements" items={snap.elements} value={rule.elementIds} onChange={(v) => upd({ elementIds: v })} />
                            </>
                          )}
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
              <p className="muted small">Card types without a keywords field only get a keyword when its "Types" list names them.</p>
            </div>
          )}

          {tab === "abilities" && (
            <div className="stack">
              <RangeInput label="Abilities per card" value={recipe.abilitiesPerCard} max={5} onChange={(r) => set({ abilitiesPerCard: r })} />
              <p className="muted small">Cards with no stats (such as spells) always get at least one, and take more while they have points left.</p>
              <fieldset>
                <legend>What abilities aim at</legend>
                <div className="row wrap">
                  <label>
                    Cards in play are in
                    <select value={recipe.abilityTargets.playZoneId ?? ""} onChange={(e) => set({ abilityTargets: { ...recipe.abilityTargets, playZoneId: e.target.value || null } })}>
                      <option value="">First play zone</option>
                      {snap.rules.zones.map((z) => (
                        <option key={z.id} value={z.id}>
                          {z.name}
                        </option>
                      ))}
                    </select>
                  </label>
                  <label>
                    Card type they aim at
                    <select value={recipe.abilityTargets.cardTypeId ?? ""} onChange={(e) => set({ abilityTargets: { ...recipe.abilityTargets, cardTypeId: e.target.value || null } })}>
                      <option value="">None</option>
                      {snap.cardTypes.map((t) => (
                        <option key={t.id} value={t.id}>
                          {t.name}
                        </option>
                      ))}
                    </select>
                  </label>
                  <label>
                    Stat damage lowers
                    <select value={recipe.abilityTargets.damageField ?? ""} onChange={(e) => set({ abilityTargets: { ...recipe.abilityTargets, damageField: e.target.value || null } })}>
                      <option value="">None</option>
                      {numberFields.map((f) => (
                        <option key={f.id} value={f.id}>
                          {f.name}
                        </option>
                      ))}
                    </select>
                  </label>
                  <label>
                    Stat buffs raise
                    <select value={recipe.abilityTargets.buffField ?? ""} onChange={(e) => set({ abilityTargets: { ...recipe.abilityTargets, buffField: e.target.value || null } })}>
                      <option value="">None</option>
                      {numberFields.map((f) => (
                        <option key={f.id} value={f.id}>
                          {f.name}
                        </option>
                      ))}
                    </select>
                  </label>
                  <label>
                    Players' life
                    <select value={recipe.abilityTargets.playerResourceId ?? ""} onChange={(e) => set({ abilityTargets: { ...recipe.abilityTargets, playerResourceId: e.target.value || null } })}>
                      <option value="">None</option>
                      {snap.resources.map((r) => (
                        <option key={r.id} value={r.id}>
                          {r.name}
                        </option>
                      ))}
                    </select>
                  </label>
                  <label>
                    Resource players gain
                    <select value={recipe.abilityTargets.gainResourceId ?? ""} onChange={(e) => set({ abilityTargets: { ...recipe.abilityTargets, gainResourceId: e.target.value || null } })}>
                      <option value="">None</option>
                      {snap.resources.map((r) => (
                        <option key={r.id} value={r.id}>
                          {r.name}
                        </option>
                      ))}
                    </select>
                  </label>
                </div>
              </fieldset>

              <table className="table compact" aria-label="Simple abilities">
                <thead>
                  <tr>
                    <th>Simple ability</th>
                    <th>Amount</th>
                    <th>Weight</th>
                    <th>Points per amount</th>
                    <th>Only on</th>
                    <th />
                  </tr>
                </thead>
                <tbody>
                  {simpleRules.map(({ a, i }) => (
                    <tr key={i}>
                      <td title={PATTERN_HELP[a.pattern]}>
                        {PATTERN_LABELS[a.pattern] ?? a.pattern}
                        {a.pattern === "damage" && (
                          <select aria-label="Damage target" value={a.target || "card"} onChange={(e) => updateAbility(i, { target: e.target.value })}>
                            <option value="card">to an enemy card</option>
                            <option value="player">to the enemy player</option>
                          </select>
                        )}
                      </td>
                      <td>
                        <RangeInput label={`${PATTERN_LABELS[a.pattern]} amount`} value={a.amount} max={20} onChange={(r) => updateAbility(i, { amount: r })} />
                      </td>
                      <td>
                        <input type="number" className="narrow" aria-label={`${PATTERN_LABELS[a.pattern]} weight`} min={0} value={a.weight} onChange={(e) => updateAbility(i, { weight: Number(e.target.value) || 0 })} />
                      </td>
                      <td>
                        <input type="number" className="narrow" aria-label={`${PATTERN_LABELS[a.pattern]} points`} min={0} step={0.25} value={a.points} placeholder="Default" onChange={(e) => updateAbility(i, { points: Number(e.target.value) || 0 })} />
                      </td>
                      <td>
                        <MultiPick label="Types" items={snap.cardTypes} value={a.cardTypeIds ?? []} onChange={(v) => updateAbility(i, { cardTypeIds: v })} />
                      </td>
                      <td>
                        <button className="link danger-text" onClick={() => set({ abilities: recipe.abilities.filter((_, j) => j !== i) })}>
                          Remove
                        </button>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
              <p className="muted small">Points per amount: 0 uses the ability's own price (hover a name to see it).</p>
              <label>
                Add a simple ability
                <select
                  value=""
                  onChange={(e) => {
                    if (!e.target.value) return;
                    set({ abilities: [...recipe.abilities, { pattern: e.target.value, weight: 1, amount: { min: 1, max: 2 }, target: e.target.value === "damage" ? "card" : "", cardTypeIds: [], points: 0 }] });
                  }}
                >
                  <option value="">Choose…</option>
                  {Object.entries(PATTERN_LABELS).map(([k, l]) => (
                    <option key={k} value={k}>
                      {l}
                    </option>
                  ))}
                </select>
              </label>

              <fieldset>
                <legend>Your own abilities to generate</legend>
                <p className="muted small">
                  Build any ability, or copy one from a card, and give it points and a weight. Cards that get it receive their own copy, with its text from the ability's preview (or its own rules text).
                </p>
                <AbilityListEditor
                  label="Abilities to generate"
                  snap={snap}
                  disabled={readOnly}
                  value={customRules.map((r) => r.ability as Ability).filter(Boolean)}
                  onChange={(list) => {
                    const byId = new Map(customRules.map((r) => [(r.ability as Ability | undefined)?.id, r]));
                    const next: GenAbilityRule[] = list.map((ab) => {
                      const old = byId.get(ab.id);
                      return old ? { ...old, ability: ab } : { pattern: "custom", weight: 1, amount: { min: 1, max: 1 }, target: "", cardTypeIds: [], points: 2, ability: ab, text: "", label: ab.name };
                    });
                    set({ abilities: [...recipe.abilities.filter((a) => a.pattern !== "custom"), ...next] });
                  }}
                />
                {customRules.length > 0 && (
                  <table className="table compact" aria-label="Your abilities' points">
                    <thead>
                      <tr>
                        <th>Ability</th>
                        <th>Points</th>
                        <th>Weight</th>
                        <th>Only on</th>
                      </tr>
                    </thead>
                    <tbody>
                      {customRules.map((r) => {
                        const i = recipe.abilities.indexOf(r);
                        const name = r.ability?.name || "Ability";
                        return (
                          <tr key={r.ability?.id ?? i}>
                            <td>{name}</td>
                            <td>
                              <input type="number" className="narrow" aria-label={`${name} points`} min={0} step={0.25} value={r.points} onChange={(e) => updateAbility(i, { points: Number(e.target.value) || 0 })} />
                            </td>
                            <td>
                              <input type="number" className="narrow" aria-label={`${name} weight`} min={0} value={r.weight} onChange={(e) => updateAbility(i, { weight: Number(e.target.value) || 0 })} />
                            </td>
                            <td>
                              <MultiPick label="Types" items={snap.cardTypes} value={r.cardTypeIds ?? []} onChange={(v) => updateAbility(i, { cardTypeIds: v })} />
                            </td>
                          </tr>
                        );
                      })}
                    </tbody>
                  </table>
                )}
              </fieldset>

              <fieldset>
                <legend>Cards that need a hand-made ability</legend>
                <div className="row wrap">
                  <Num label="Share of cards (%)" value={recipe.customAbilityShare} min={0} max={100} onChange={(n) => set({ customAbilityShare: n })} />
                  <Num label="Points kept for it" value={recipe.customAbilityPoints} min={0} step={0.5} onChange={(n) => set({ customAbilityPoints: n })} />
                </div>
                <p className="muted small">
                  These cards are made a little weaker to leave room, and are marked <strong>Needs ability</strong> in the card library until you add one. Rarer cards are picked first.
                </p>
              </fieldset>
            </div>
          )}

          {tab === "stats" && (
            <div className="stack">
              <table className="table compact" aria-label="Stats">
                <thead>
                  <tr>
                    <th>Stat</th>
                    <th>Role</th>
                    <th>From</th>
                    <th>To</th>
                    <th>Points each</th>
                  </tr>
                </thead>
                <tbody>
                  {recipe.stats.map((s, i) => {
                    const upd = (patch: Partial<typeof s>) => set({ stats: recipe.stats.map((x, j) => (j === i ? { ...x, ...patch } : x)) });
                    return (
                      <tr key={s.field}>
                        <td>{fieldLabel(s.field)}</td>
                        <td>
                          <select aria-label={`${fieldLabel(s.field)} role`} value={s.role} onChange={(e) => upd({ role: e.target.value as GenStatRole })}>
                            <option value="strength">Strength (higher is better)</option>
                            <option value="drawback">Drawback (higher is worse)</option>
                            <option value="fixed">Always the same</option>
                          </select>
                        </td>
                        {s.role === "fixed" ? (
                          <td colSpan={3}>
                            <input type="number" className="narrow" aria-label={`${fieldLabel(s.field)} value`} value={s.fixed} onChange={(e) => upd({ fixed: Number(e.target.value) || 0 })} />
                          </td>
                        ) : (
                          <>
                            <td>
                              <input type="number" className="narrow" aria-label={`${fieldLabel(s.field)} from`} value={s.min} onChange={(e) => upd({ min: Number(e.target.value) || 0 })} />
                            </td>
                            <td>
                              <input type="number" className="narrow" aria-label={`${fieldLabel(s.field)} to`} value={s.max} onChange={(e) => upd({ max: Number(e.target.value) || 0 })} />
                            </td>
                            <td>
                              <input type="number" className="narrow" aria-label={`${fieldLabel(s.field)} points each`} step={0.25} min={0} value={s.points} onChange={(e) => upd({ points: Number(e.target.value) || 0 })} />
                            </td>
                          </>
                        )}
                      </tr>
                    );
                  })}
                </tbody>
              </table>
              {recipe.stats.length === 0 && <p className="muted">The card types have no number fields.</p>}

              <fieldset>
                <legend>Element leans</legend>
                <p className="muted small">An element can favor a stat, such as Earth leaning to Health. Weight 1 makes that stat twice as likely to get each point.</p>
                {recipe.statLeans.map((l, i) => (
                  <div key={i} className="row wrap">
                    <select aria-label="Lean element" value={l.elementId} onChange={(e) => set({ statLeans: recipe.statLeans.map((x, j) => (j === i ? { ...x, elementId: e.target.value } : x)) })}>
                      {snap.elements.map((e) => (
                        <option key={e.id} value={e.id}>
                          {e.name}
                        </option>
                      ))}
                    </select>
                    <span>leans to</span>
                    <select aria-label="Lean stat" value={l.field} onChange={(e) => set({ statLeans: recipe.statLeans.map((x, j) => (j === i ? { ...x, field: e.target.value } : x)) })}>
                      {recipe.stats.map((s) => (
                        <option key={s.field} value={s.field}>
                          {fieldLabel(s.field)}
                        </option>
                      ))}
                    </select>
                    <Num label="Weight" value={l.weight} min={0} max={3} step={0.5} onChange={(n) => set({ statLeans: recipe.statLeans.map((x, j) => (j === i ? { ...x, weight: n } : x)) })} />
                    <button className="link danger-text" onClick={() => set({ statLeans: recipe.statLeans.filter((_, j) => j !== i) })}>
                      Remove
                    </button>
                  </div>
                ))}
                <button disabled={!snap.elements.length || !recipe.stats.length} onClick={() => set({ statLeans: [...recipe.statLeans, { elementId: snap.elements[0]?.id ?? "", field: recipe.stats[0]?.field ?? "", weight: 1 }] })}>
                  Add a lean
                </button>
              </fieldset>

              <fieldset>
                <legend>Cost</legend>
                <div className="row wrap">
                  <Num label="Lowest cost" value={recipe.cost.min} min={0} max={99} onChange={(n) => set({ cost: { ...recipe.cost, min: n } })} />
                  <Num label="Highest cost" value={recipe.cost.max} min={0} max={99} onChange={(n) => set({ cost: { ...recipe.cost, max: n } })} />
                  <label>
                    Curve
                    <select value={recipe.cost.shape} onChange={(e) => set({ cost: { ...recipe.cost, shape: e.target.value } })}>
                      <option value="flat">Flat</option>
                      <option value="low">More cheap cards</option>
                      <option value="middle">More middle costs</option>
                      <option value="high">More expensive cards</option>
                      <option value="custom">Set by hand</option>
                    </select>
                  </label>
                  <Num
                    label="Own element share (%)"
                    title="For element costs: how much is the card's own element; the rest is Any"
                    value={Math.round(recipe.cost.ownElementShare * 100)}
                    min={0}
                    max={100}
                    step={5}
                    onChange={(n) => set({ cost: { ...recipe.cost, ownElementShare: n / 100 } })}
                  />
                  <label>
                    Resource cost in
                    <select value={recipe.cost.resourceId ?? ""} onChange={(e) => set({ cost: { ...recipe.cost, resourceId: e.target.value || null } })}>
                      <option value="">First resource</option>
                      {snap.resources.map((r) => (
                        <option key={r.id} value={r.id}>
                          {r.name}
                        </option>
                      ))}
                    </select>
                  </label>
                </div>
                {recipe.cost.shape === "custom" && (
                  <div className="row wrap" aria-label="Cards per cost">
                    {Array.from({ length: Math.max(0, recipe.cost.max - recipe.cost.min + 1) }, (_, k) => recipe.cost.min + k).map((c) => (
                      <Num key={c} label={`Cost ${c}`} value={recipe.cost.weights[String(c)] ?? 0} min={0} onChange={(n) => set({ cost: { ...recipe.cost, weights: { ...recipe.cost.weights, [String(c)]: n } } })} />
                    ))}
                  </div>
                )}
              </fieldset>
            </div>
          )}

          {tab === "power" && (
            <div className="stack">
              <label>
                Power compared to your cards: <strong>{SLIDER_LABELS[recipe.power.slider] ?? recipe.power.slider}</strong>
                <input type="range" min={-3} max={3} step={1} value={recipe.power.slider} aria-label="Power" onChange={(e) => set({ power: { ...recipe.power, slider: Number(e.target.value) } })} />
              </label>
              <div className="row wrap">
                <label>
                  Show it through
                  <select value={recipe.power.applyTo} onChange={(e) => set({ power: { ...recipe.power, applyTo: e.target.value } })}>
                    <option value="stats">Stats and abilities (same cost)</option>
                    <option value="cost">Cost (same stats)</option>
                    <option value="both">Both, half each</option>
                  </select>
                </label>
                <label>
                  Variety
                  <select value={recipe.power.variety} onChange={(e) => set({ power: { ...recipe.power, variety: e.target.value } })}>
                    <option value="low">Low (within 5%)</option>
                    <option value="medium">Medium (within 10%)</option>
                    <option value="high">High (within 20%)</option>
                  </select>
                </label>
              </div>
              <fieldset>
                <legend>Budget</legend>
                <label className="checkbox">
                  <input type="checkbox" checked={recipe.power.calibrate} onChange={(e) => set({ power: { ...recipe.power, calibrate: e.target.checked } })} />
                  Work the numbers out from my own cards (8 or more of a type)
                </label>
                <div className="row wrap">
                  <Num label="Points for a free card" value={recipe.power.base} min={0} step={0.5} onChange={(n) => set({ power: { ...recipe.power, base: n } })} />
                  <Num label="Points per cost" value={recipe.power.perCost} min={0} step={0.25} onChange={(n) => set({ power: { ...recipe.power, perCost: n } })} />
                  <Num label="Extra points per extra element" value={recipe.power.hybridBonus} step={0.25} onChange={(n) => set({ power: { ...recipe.power, hybridBonus: n } })} />
                </div>
                {preview && preview.calibration.length > 0 && (
                  <ul className="small muted" aria-label="Calibration">
                    {preview.calibration.map((c) => (
                      <li key={c.cardTypeId}>
                        {nameIn(snap.cardTypes, c.cardTypeId)}:{" "}
                        {c.used ? `measured ${c.cards} of your cards: ${c.base} points + ${c.perCost} per cost` : `only ${c.cards} of your cards to measure, so the numbers above are used`}
                      </li>
                    ))}
                  </ul>
                )}
              </fieldset>
              <WeightTable label="Rarity" unit="Share" items={snap.rarities} value={recipe.rarities} bonus onChange={(v) => set({ rarities: v })} />
              {snap.rules.packs?.packs?.length ? (
                <button
                  onClick={() => {
                    const p = snap.rules.packs?.packs?.[0] as { rarityWeights?: Record<string, number> } | undefined;
                    const w = p?.rarityWeights ?? {};
                    set({ rarities: snap.rarities.map((r) => ({ id: r.id, weight: w[r.id] ?? 10, bonus: recipe.rarities.find((x) => x.id === r.id)?.bonus ?? 0 })) });
                  }}
                >
                  Match my first pack's rarity weights
                </button>
              ) : null}
            </div>
          )}

          {tab === "names" && (
            <div className="stack">
              <label>
                Names
                <select value={recipe.names.mode} onChange={(e) => set({ names: { ...recipe.names, mode: e.target.value } })}>
                  <option value="words">Words from the lists below ("Ember Hound")</option>
                  <option value="numbered">Numbered ("Fire Unit 014")</option>
                </select>
              </label>
              {recipe.names.mode === "words" && (
                <>
                  <WordLists
                    title="First words, by element"
                    keys={[...snap.elements, { id: "", name: "Any element" }]}
                    lists={recipe.names.first}
                    onChange={(first) => set({ names: { ...recipe.names, first } })}
                  />
                  <WordLists
                    title="Last words, by card type"
                    keys={[...snap.cardTypes, { id: "", name: "Any type" }]}
                    lists={recipe.names.last}
                    onChange={(last) => set({ names: { ...recipe.names, last } })}
                  />
                  <label className="check">
                    <input
                      type="checkbox"
                      checked={recipe.names.patterns ?? true}
                      onChange={(e) => set({ names: { ...recipe.names, patterns: e.target.checked } })}
                    />
                    Mix name shapes
                    <small className="muted"> "Ember Hound", "Hound of Cinders", "Ember Hound, the Kindler", and "The Ember Hound" for the rarest cards.</small>
                  </label>
                  {(recipe.names.patterns ?? true) && (
                    <WordLists
                      title='Endings, by element (start with "of" or "the")'
                      keys={[...snap.elements, { id: "", name: "Any element" }]}
                      lists={recipe.names.epithets ?? []}
                      onChange={(epithets) => set({ names: { ...recipe.names, epithets } })}
                    />
                  )}
                </>
              )}
              <fieldset>
                <legend>Subtypes and tags</legend>
                <label>
                  Field
                  <select value={recipe.tags.field} onChange={(e) => set({ tags: { ...recipe.tags, field: e.target.value } })}>
                    <option value="">None</option>
                    {tagFields.map((f) => (
                      <option key={f.id} value={f.id}>
                        {f.name}
                      </option>
                    ))}
                  </select>
                </label>
                {recipe.tags.field &&
                  recipe.tags.values.map((v, i) => (
                    <div key={i} className="row wrap">
                      <input aria-label={`Tag ${i + 1}`} value={v.value} maxLength={40} onChange={(e) => set({ tags: { ...recipe.tags, values: recipe.tags.values.map((x, j) => (j === i ? { ...x, value: e.target.value } : x)) } })} />
                      <MultiPick label="Only for" items={snap.elements} value={v.elementIds} none="Any element" onChange={(ids) => set({ tags: { ...recipe.tags, values: recipe.tags.values.map((x, j) => (j === i ? { ...x, elementIds: ids } : x)) } })} />
                      <button className="link danger-text" onClick={() => set({ tags: { ...recipe.tags, values: recipe.tags.values.filter((_, j) => j !== i) } })}>
                        Remove
                      </button>
                    </div>
                  ))}
                {recipe.tags.field && <button onClick={() => set({ tags: { ...recipe.tags, values: [...recipe.tags.values, { value: "", elementIds: [] }] } })}>Add a value</button>}
              </fieldset>
            </div>
          )}
        </section>

        <section className="panel generator-preview" aria-label="Preview">
          <div className="row wrap">
            <button className="primary" disabled={busy || readOnly} onClick={() => void runPreview(false)}>
              {preview ? "Make again" : "Preview cards"}
            </button>
            {preview && (
              <button disabled={busy} onClick={() => void runPreview(true)}>
                Reroll all
              </button>
            )}
            <span className="spacer" />
            {preview && (
              <button className="primary" disabled={busy || readOnly || creatable === 0} onClick={() => void create()}>
                Create {creatable} cards
              </button>
            )}
          </div>
          {!preview && <p className="muted">Set the rules on the left, then press Preview cards. Nothing is saved until you create the cards.</p>}
          {preview && (
            <>
              <SummaryStrip preview={preview} snap={snap} />
              {preview.warnings.length > 0 && (
                <Notice kind="warning">
                  <ul className="small">
                    {preview.warnings.map((w) => (
                      <li key={w}>{w}</li>
                    ))}
                  </ul>
                </Notice>
              )}
              <ul className="card-grid generator-grid" aria-label="Generated cards">
                {preview.cards.map((c, i) => (
                  <li key={i} className={`card-tile${locked.has(i) ? " selected" : ""}`}>
                    <div className="tile-body">
                      <CardFace card={asCard(c, i)} snap={snap} className="tile-face" fallback={<div className="tile-art">{c.name.slice(0, 1)}</div>} />
                      <strong>{c.name}</strong>
                      <small className="muted">
                        {nameIn(snap.cardTypes, c.cardTypeId)}
                        {c.slot.rarityId && ` · ${nameIn(snap.rarities, c.slot.rarityId)}`}
                      </small>
                      <small>
                        {c.spent + c.reserved} of {c.budget} points
                        {c.flag && <span className={`badge ${c.flag === "over" ? "warning" : ""}`}>{c.flag === "over" ? "Over budget" : "Under budget"}</span>}
                        {c.slot.needsAbility && <span className="badge">Needs ability</span>}
                        {c.slot.role && <span className="badge">{ROLE_LABELS[c.slot.role] ?? c.slot.role}</span>}
                      </small>
                      {c.problems.length > 0 && <small className="danger-text">Can't be created: {c.problems.join("; ")}</small>}
                    </div>
                    <div className="row wrap small">
                      <button
                        className="link"
                        aria-pressed={locked.has(i)}
                        onClick={() => {
                          const n = new Set(locked);
                          if (n.has(i)) n.delete(i);
                          else n.add(i);
                          setLocked(n);
                        }}
                      >
                        {locked.has(i) ? "Unlock" : "Lock"}
                      </button>
                      <button className="link" disabled={locked.has(i)} onClick={() => void reroll(i)}>
                        Reroll
                      </button>
                      <button
                        className="link danger-text"
                        onClick={() => {
                          setPreview({ ...preview, cards: preview.cards.filter((_, j) => j !== i) });
                          setLocked(new Set([...locked].filter((x) => x !== i).map((x) => (x > i ? x - 1 : x))));
                          setOpen(null);
                        }}
                      >
                        Remove
                      </button>
                      <button className="link" aria-expanded={open === i} onClick={() => setOpen(open === i ? null : i)}>
                        Points
                      </button>
                    </div>
                    {open === i && (
                      <ul className="small points-list" aria-label={`${c.name} points`}>
                        {c.points.map((p, k) => (
                          <li key={k}>
                            {p.label}: {p.points}
                          </li>
                        ))}
                        {c.points.length === 0 && <li>Nothing to spend points on.</li>}
                      </ul>
                    )}
                  </li>
                ))}
              </ul>
            </>
          )}
        </section>
      </div>

      <section className="panel" aria-label="Generated batches">
        <h2>Generated batches</h2>
        {batches.length === 0 ? (
          <p className="muted small">No generated cards yet.</p>
        ) : (
          <table className="table compact">
            <thead>
              <tr>
                <th>Recipe</th>
                <th>Made</th>
                <th>Cards</th>
                <th>Edited since</th>
                <th />
              </tr>
            </thead>
            <tbody>
              {batches.map((b) => (
                <tr key={b.batchId}>
                  <td>{b.recipe || "Generated"}</td>
                  <td>{new Date(b.createdAt).toLocaleString()}</td>
                  <td>
                    <Link to={`/cards?batch=${b.batchId}`}>{b.cards}</Link>
                  </td>
                  <td>{b.edited}</td>
                  <td>
                    <button className="danger-text" disabled={readOnly} onClick={() => (setUndoEdited(false), setUndo(b))}>
                      Undo batch…
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </section>

      {undo && (
        <ConfirmDialog
          title="Undo this generated batch?"
          confirmLabel="Move to trash"
          message={
            <>
              <p>
                The {undo.cards} cards made by "{undo.recipe || "Generated"}" move to the trash, where you can restore them.
              </p>
              {undo.edited > 0 && (
                <label className="checkbox">
                  <input type="checkbox" checked={undoEdited} onChange={(e) => setUndoEdited(e.target.checked)} />
                  Also move the {undo.edited} cards edited since they were made
                </label>
              )}
            </>
          }
          onConfirm={() => void undoBatch()}
          onCancel={() => setUndo(null)}
        />
      )}
      {confirmDelete && recipeId && (
        <ConfirmDialog
          title="Delete this recipe?"
          danger
          confirmLabel="Delete recipe"
          message={<p>Cards made with it are kept.</p>}
          onCancel={() => setConfirmDelete(false)}
          onConfirm={() => {
            setConfirmDelete(false);
            api.generatorDeleteRecipe(recipeId).then(
              () => {
                setRecipeId(null);
                setNotice("Deleted the recipe.");
                reloadLists();
              },
              (e) => setError(errorMessage(e)),
            );
          }}
        />
      )}
    </>
  );
}

function WordLists({ title, keys, lists, onChange }: { title: string; keys: { id: string; name: string }[]; lists: { key: string; words: string[] }[]; onChange: (l: { key: string; words: string[] }[]) => void }) {
  return (
    <fieldset>
      <legend>{title}</legend>
      <p className="muted small">Separate words with commas. An empty list uses the "Any" list.</p>
      {keys.map((k) => {
        const words = lists.find((l) => l.key === k.id)?.words ?? [];
        return (
          <label key={k.id || "any"} className="word-list">
            {k.name}
            <input
              value={words.join(", ")}
              onChange={(e) => {
                const w = e.target.value.split(",").map((x) => x.trimStart());
                const rest = lists.filter((l) => l.key !== k.id);
                onChange(w.join("").trim() ? [...rest, { key: k.id, words: w }] : rest);
              }}
            />
          </label>
        );
      })}
    </fieldset>
  );
}

function SummaryStrip({ preview, snap }: { preview: GenPreview; snap: SetupSnapshot }) {
  const s = preview.summary;
  const list = (m: Record<string, number>, items: { id: string; name: string }[], none = "None") =>
    Object.entries(m)
      .map(([k, n]) => `${k === "" ? none : nameIn(items, k) || k} ${n}`)
      .join(", ");
  return (
    <dl className="generator-summary small" aria-label="Batch summary">
      <div>
        <dt>Cards</dt>
        <dd>
          {preview.cards.length} (seed {preview.seed})
        </dd>
      </div>
      <div>
        <dt>Cost curve</dt>
        <dd>
          {Object.entries(s.byCost)
            .map(([c, n]) => `${c}: ${n}`)
            .join(", ")}
        </dd>
      </div>
      <div>
        <dt>Types</dt>
        <dd>{list(s.byType, snap.cardTypes)}</dd>
      </div>
      <div>
        <dt>Elements</dt>
        <dd>
          {list(s.byElement, snap.elements, "No element")}
          {s.hybrids > 0 && ` (${s.hybrids} hybrids)`}
        </dd>
      </div>
      <div>
        <dt>Rarity</dt>
        <dd>{list(s.byRarity, snap.rarities)}</dd>
      </div>
      <div>
        <dt>Average budget</dt>
        <dd>{s.averageBudget} points</dd>
      </div>
      {(s.flagged > 0 || s.needsAbility > 0 || s.withProblems > 0) && (
        <div>
          <dt>Flags</dt>
          <dd>
            {[s.flagged && `${s.flagged} off budget`, s.needsAbility && `${s.needsAbility} need an ability`, s.withProblems && `${s.withProblems} can't be created`].filter(Boolean).join(", ")}
          </dd>
        </div>
      )}
    </dl>
  );
}
