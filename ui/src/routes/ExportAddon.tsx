// Export as addon: describe the addon, pick what goes in, and see (from the
// core) what it will contain before anything is written. References are
// added automatically, item keys are kept between exports, and the file is
// checked like any downloaded addon before it is saved.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Link, Navigate } from "react-router-dom";
import { api, errorMessage } from "../api/client";
import { dialogs } from "../api/dialogs";
import type { Card, ExportDefaults, ExportPlan, ExportRequest, ExportResult, SetupItem, SetupKind, SetupSnapshot } from "../api/types";
import { Notice, PageHeader, Section, formatDate } from "../components/ui";
import { useApp } from "../state/AppContext";

const KINDS: { kind: SetupKind; key: keyof SetupSnapshot; label: string }[] = [
  { kind: "cardType", key: "cardTypes", label: "Card types" },
  { kind: "element", key: "elements", label: "Elements" },
  { kind: "resource", key: "resources", label: "Resources" },
  { kind: "keyword", key: "keywords", label: "Keywords" },
  { kind: "requirement", key: "requirements", label: "Summoning requirements" },
  { kind: "rarity", key: "rarities", label: "Rarities" },
  { kind: "cardSet", key: "cardSets", label: "Sets" },
  { kind: "template", key: "templates", label: "Templates" },
  { kind: "visualEffect", key: "visualEffects", label: "Visual effects" },
  { kind: "aiOpponent", key: "aiOpponents", label: "Computer opponents" },
  { kind: "scenario", key: "scenarios", label: "Scenarios" },
];

const KIND_LABEL: Record<SetupKind, string> = {
  cardType: "Card type",
  element: "Element",
  resource: "Resource",
  keyword: "Keyword",
  requirement: "Summoning requirement",
  rarity: "Rarity",
  template: "Template",
  visualEffect: "Visual effect",
  aiOpponent: "Computer opponent",
  cardSet: "Set",
  scenario: "Scenario",
};

const sel = (kind: SetupKind, id: string) => `${kind}:${id}`;

export function ExportAddon() {
  const { project } = useApp();
  const [defaults, setDefaults] = useState<ExportDefaults | null>(null);
  const [req, setReq] = useState<ExportRequest | null>(null);
  const [setup, setSetup] = useState<SetupSnapshot | null>(null);
  const [cards, setCards] = useState<Card[]>([]);
  const [plan, setPlan] = useState<ExportPlan | null>(null);
  const [result, setResult] = useState<ExportResult | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const planSeq = useRef(0);

  useEffect(() => {
    if (!project) return;
    void (async () => {
      try {
        const [d, s, c] = await Promise.all([api.addonExportDefaults(), api.getSetup(), api.listCards({})]);
        setDefaults(d);
        setReq(d.request);
        setSetup(s);
        setCards(c);
      } catch (e) {
        setError(errorMessage(e));
      }
    })();
  }, [project]);

  const refreshPlan = useCallback(async (r: ExportRequest) => {
    const seq = ++planSeq.current;
    try {
      const p = await api.planAddonExport(r);
      if (seq === planSeq.current) setPlan(p);
    } catch (e) {
      if (seq === planSeq.current) setError(errorMessage(e));
    }
  }, []);
  useEffect(() => {
    if (!req) return;
    const t = setTimeout(() => void refreshPlan(req), 250);
    return () => clearTimeout(t);
  }, [req, refreshPlan]);

  const chosen = useMemo(() => new Set((req?.items ?? []).map((i) => sel(i.kind, i.id))), [req]);
  const added = useMemo(() => new Map((plan?.items ?? []).filter((i) => !i.chosen).map((i) => [sel(i.kind, i.id), i])), [plan]);

  if (!project) return <Navigate to="/projects" replace />;
  if (!req || !setup || !defaults) {
    return (
      <>
        <PageHeader title="Export as addon" />
        {error ? <Notice kind="error">{error}</Notice> : <p className="muted">Loading…</p>}
      </>
    );
  }

  const update = (patch: Partial<ExportRequest>) => {
    setResult(null);
    setReq({ ...req, ...patch });
  };
  const details = (patch: Partial<ExportRequest["details"]>) => update({ details: { ...req.details, ...patch } });
  const toggle = (kind: SetupKind, id: string, on: boolean) =>
    update({ items: on ? [...req.items, { kind, id }] : req.items.filter((i) => !(i.kind === kind && i.id === id)) });
  const setKind = (kind: SetupKind, items: SetupItem[], on: boolean) =>
    update({ items: [...req.items.filter((i) => i.kind !== kind), ...(on ? items.map((i) => ({ kind, id: i.id })) : [])] });
  const toggleCard = (id: string, on: boolean) => update({ cards: on ? [...req.cards, id] : req.cards.filter((c) => c !== id) });

  const doExport = async (chooseFile: boolean) => {
    setError(null);
    let dest: string | null = null;
    if (chooseFile) {
      dest = await dialogs.saveAddon(`${req.details.name || "addon"}-${req.details.version}.cfaddon`);
      if (!dest) return;
    }
    setBusy(true);
    try {
      const r = await api.exportAddon(req, dest);
      setResult(r);
      const d = await api.addonExportDefaults();
      setDefaults(d);
      setReq(d.request);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const blocked = !plan || plan.errors.length > 0;
  return (
    <>
      <PageHeader
        title="Export as addon"
        subtitle="Share this project's game setup as one .cfaddon file. Anyone can install it from their Addons screen."
        actions={<Link to="/addons" className="button-link">Back to Addons</Link>}
      />
      {error && (
        <Notice kind="error" onDismiss={() => setError(null)}>
          {error}
        </Notice>
      )}
      {result && (
        <Notice kind="success" onDismiss={() => setResult(null)}>
          Exported {result.report.manifest?.name} {result.report.manifest?.version} to <span className="mono">{result.path}</span>. It passed the same check anyone installing it will see.
        </Notice>
      )}

      <Section title="About the addon">
        <div className="stack">
          {defaults.exportedBefore && (
            <p className="muted small">
              Last exported as version {defaults.previousVersion}
              {defaults.lastExportedAt ? ` on ${formatDate(defaults.lastExportedAt)}` : ""}. The id stays the same so people who installed it can update.
            </p>
          )}
          <label>
            Id
            <input value={req.details.id} disabled={defaults.exportedBefore} onChange={(e) => details({ id: e.target.value.toLowerCase() })} placeholder="yourname.my-game" />
            <span className="muted small">Your name, a dot, then the addon's name. Effects packed in the addon must start with the same first part.</span>
          </label>
          <label>
            Name
            <input value={req.details.name} maxLength={80} onChange={(e) => details({ name: e.target.value })} />
          </label>
          <label>
            Version
            <input value={req.details.version} onChange={(e) => details({ version: e.target.value })} />
            {plan && plan.suggestedVersion !== req.details.version && (
              <span className="small">
                Suggested: {plan.suggestedVersion}{" "}
                <button type="button" className="link" onClick={() => details({ version: plan.suggestedVersion })}>
                  Use it
                </button>
              </span>
            )}
          </label>
          <label>
            Kind
            <select
              value={req.details.type}
              onChange={(e) => {
                const type = e.target.value as "game" | "pack";
                update({ details: { ...req.details, type }, includeRules: type === "game" && setup.rulesConfigured });
              }}
            >
              <option value="game">Game addon (a complete game, with its rules)</option>
              <option value="pack">Content pack (adds to a game)</option>
            </select>
          </label>
          <label>
            Author
            <input value={req.details.author} onChange={(e) => details({ author: e.target.value })} />
          </label>
          <label>
            Description
            <textarea rows={3} value={req.details.description} onChange={(e) => details({ description: e.target.value })} />
          </label>
          <label>
            License <span className="muted">(optional, for example CC-BY-4.0)</span>
            <input value={req.details.license} onChange={(e) => details({ license: e.target.value })} />
          </label>
          <label>
            Tags <span className="muted">(comma separated)</span>
            <input
              value={req.details.tags.join(", ")}
              onChange={(e) => details({ tags: e.target.value.split(",").map((t) => t.trimStart()) })}
            />
          </label>
        </div>
      </Section>

      <Section title="What goes in">
        <div className="stack">
          <label className="check">
            <input type="checkbox" checked={req.includeRules} disabled={!setup.rulesConfigured} onChange={(e) => update({ includeRules: e.target.checked })} />
            Game rules (zones, phases, turns, deck rules)
          </label>
          <label className="check">
            <input type="checkbox" checked={req.copyDependencies} onChange={(e) => update({ copyDependencies: e.target.checked })} />
            Copy items that came from other addons (otherwise those addons become requirements)
          </label>
          {KINDS.map(({ kind, key, label }) => {
            const items = setup[key] as SetupItem[];
            if (items.length === 0) return null;
            return (
              <fieldset key={kind}>
                <legend>
                  {label}{" "}
                  <button type="button" className="link" onClick={() => setKind(kind, items, true)}>
                    All
                  </button>{" "}
                  <button type="button" className="link" onClick={() => setKind(kind, items, false)}>
                    None
                  </button>
                </legend>
                {items.map((i) => {
                  const auto = added.get(sel(kind, i.id));
                  return (
                    <label key={i.id} className="check">
                      <input type="checkbox" checked={chosen.has(sel(kind, i.id))} onChange={(e) => toggle(kind, i.id, e.target.checked)} />
                      {i.name}
                      {auto && !chosen.has(sel(kind, i.id)) && <span className="muted small"> (added: needed by {auto.neededBy.join(", ")})</span>}
                    </label>
                  );
                })}
              </fieldset>
            );
          })}
          {cards.length > 0 && (
            <fieldset>
              <legend>
                Sample cards{" "}
                <button type="button" className="link" onClick={() => update({ cards: cards.map((c) => c.id) })}>
                  All
                </button>{" "}
                <button type="button" className="link" onClick={() => update({ cards: [] })}>
                  None
                </button>
              </legend>
              {cards.map((c) => (
                <label key={c.id} className="check">
                  <input type="checkbox" checked={req.cards.includes(c.id)} onChange={(e) => toggleCard(c.id, e.target.checked)} />
                  {c.name}
                </label>
              ))}
            </fieldset>
          )}
        </div>
      </Section>

      <Section title="Check">
        {!plan ? (
          <p className="muted">Checking…</p>
        ) : (
          <div className="stack" aria-label="Export check">
            <p>
              {plan.items.filter((i) => !i.dependency).length} items, {plan.cards.length} sample cards, {plan.assets.length} images and fonts,{" "}
              {plan.effects.filter((e) => e.bundled).length} custom effects{plan.rules ? ", game rules" : ""}.
            </p>
            {(plan.items.some((i) => !i.chosen && !i.dependency) || plan.cards.some((c) => c.neededBy?.length)) && (
              <details>
                <summary>Added because something needs them</summary>
                <ul className="small">
                  {plan.items
                    .filter((i) => !i.chosen && !i.dependency)
                    .map((i) => (
                      <li key={sel(i.kind, i.id)}>
                        {KIND_LABEL[i.kind]} {i.name}: needed by {i.neededBy.join(", ")}
                      </li>
                    ))}
                  {plan.cards
                    .filter((c) => c.neededBy?.length)
                    .map((c) => (
                      <li key={`card:${c.id}`}>
                        Card {c.name}: needed by {c.neededBy?.join(", ")}
                      </li>
                    ))}
                </ul>
              </details>
            )}
            {plan.dependencies.length > 0 && (
              <p className="small">
                Needs these addons installed first: {plan.dependencies.map((d) => `${d.id} ${d.version}`).join(", ")}
              </p>
            )}
            {plan.effects.length > 0 && (
              <p className="small">
                Custom effects: {plan.effects.map((e) => `${e.name ?? e.id}${e.bundled ? "" : " (comes with Homebrew)"}`).join(", ")}
              </p>
            )}
            {(plan.requiresZones.length > 0 || plan.requiresPhases.length > 0) && (
              <p className="small">
                The game it is installed into must have {plan.requiresZones.length > 0 && `zones ${plan.requiresZones.join(", ")}`}
                {plan.requiresZones.length > 0 && plan.requiresPhases.length > 0 && " and "}
                {plan.requiresPhases.length > 0 && `phases ${plan.requiresPhases.join(", ")}`}.
              </p>
            )}
            {plan.errors.length > 0 && (
              <Notice kind="error">
                <ul>
                  {plan.errors.map((e) => (
                    <li key={e}>{e}</li>
                  ))}
                </ul>
              </Notice>
            )}
            {plan.warnings.length > 0 && (
              <Notice kind="warning">
                <ul>
                  {plan.warnings.map((w) => (
                    <li key={w}>{w}</li>
                  ))}
                </ul>
              </Notice>
            )}
            <div className="row">
              <button className="primary" disabled={blocked || busy || project.readOnly} onClick={() => void doExport(false)}>
                {busy ? "Exporting…" : "Export to the project's exports folder"}
              </button>
              <button disabled={blocked || busy || project.readOnly} onClick={() => void doExport(true)}>
                Export to…
              </button>
            </div>
          </div>
        )}
      </Section>
    </>
  );
}
