// Game setup: card types, elements, resources, keywords, summoning
// requirements, rarities and rules for the open project.
import { useCallback, useEffect, useState, type ReactNode } from "react";
import { Navigate, useLocation, useSearchParams } from "react-router-dom";
import { api, errorMessage } from "../api/client";
import { CommonKeywordPicker } from "../setup/commonKeywords";
import { dialogs } from "../api/dialogs";
import type { Asset, DemoUpdateCheck, RulesetImportOptions, RulesetImportReport, RulesetPreview, SetupItem, SetupKind, SetupSnapshot, UpdatePlan, Usage } from "../api/types";
import { ConfirmDialog, Modal, Notice, PageHeader } from "../components/ui";
import { useAssetsRefresh } from "../components/ImageSelect";
import { Check, MoveButtons, moveItem } from "../setup/controls";
import {
  CardSetEditor,
  CardTypeEditor,
  ElementEditor,
  KeywordEditor,
  RarityEditor,
  RequirementEditor,
  ResourceEditor,
  emptyCardSet,
  emptyCardType,
  emptyElement,
  emptyKeyword,
  emptyRarity,
  emptyRequirement,
  emptyResource,
  type EditorProps,
} from "../setup/editors";
import { RulesEditor } from "../setup/RulesEditor";
import { StyleEditor } from "../setup/StyleEditor";
import { TagsEditor } from "../setup/TagsEditor";
import { UpdateWizard } from "../addons/UpdateWizard";
import { VisualEffectEditor, emptyVisualEffect } from "../vfx/components";
import { useApp } from "../state/AppContext";
import { setsWord, termFor } from "../table/terms";
import { slugify } from "../setup/format";
import { useUnsaved } from "../studio/unsaved";

type Tab = SetupKind | "tags" | "style" | "rules";

interface KindConfig {
  kind: SetupKind;
  tab: string;
  singular: string;
  intro: string;
  items: (s: SetupSnapshot) => SetupItem[];
  empty: (s: SetupSnapshot) => unknown;
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  Editor: (p: EditorProps<any>) => ReactNode;
  summary: (item: SetupItem, s: SetupSnapshot) => string;
  /** Shown under the intro. */
  Extra?: (p: { snap: SetupSnapshot; reload: () => Promise<void>; readOnly: boolean }) => ReactNode;
}

/** A kind's config in the game's own words (what it calls a set). */
function named(k: KindConfig, s: SetupSnapshot | null): KindConfig {
  if (k.kind !== "cardSet" || !s) return k;
  return { ...k, tab: setsWord(s.rules.terms), singular: termFor(s.rules.terms, "cardSet").toLowerCase() };
}

const KINDS: KindConfig[] = [
  {
    kind: "cardType",
    tab: "Card types",
    singular: "card type",
    intro: "Card types decide which fields a card has, what it needs to be played and where it can go.",
    items: (s) => s.cardTypes,
    empty: () => emptyCardType(),
    Editor: CardTypeEditor,
    summary: (i) => `${(i.data as { fields: unknown[] }).fields.length} fields`,
  },
  {
    kind: "visualEffect",
    tab: "Visual effects",
    singular: "visual effect",
    intro: "Animations played on the game table: when a card is played or destroyed, and when its abilities act (a fireball flying to its target). Card types set defaults; each card can change them.",
    items: (s) => s.visualEffects,
    empty: () => emptyVisualEffect(),
    Editor: VisualEffectEditor,
    summary: (i) => {
      const d = i.data as { description: string; layers: unknown[] };
      return d.description || `${d.layers.length} layers`;
    },
  },
  {
    kind: "element",
    tab: "Elements",
    singular: "element",
    intro: "Elements group cards and can interact with each other.",
    items: (s) => s.elements,
    empty: () => emptyElement(),
    Editor: ElementEditor,
    summary: (i) => `${Object.keys((i.data as { relations: object }).relations).length} interactions`,
  },
  {
    kind: "resource",
    tab: "Resources",
    singular: "resource",
    intro: "Anything players count: energy, gold, health, actions. Nothing assumes mana exists.",
    items: (s) => s.resources,
    empty: () => emptyResource(),
    Editor: ResourceEditor,
    summary: (i) => {
      const d = i.data as { startingValue: number; generation: { perTurn: number } };
      return `starts at ${d.startingValue}${d.generation.perTurn ? `, +${d.generation.perTurn} per turn` : ""}`;
    },
  },
  {
    kind: "keyword",
    tab: "Keywords",
    singular: "keyword",
    intro: "Named abilities shown on cards.",
    items: (s) => s.keywords,
    empty: () => emptyKeyword(),
    Editor: KeywordEditor,
    Extra: CommonKeywordPicker,
    summary: (i) => (i.data as { reminderText: string }).reminderText,
  },
  {
    kind: "requirement",
    tab: "Summoning",
    singular: "summoning requirement",
    intro: "Conditions a card must meet to be played. Attach them to card types, or to single cards with a Summoning requirements field.",
    items: (s) => s.requirements,
    empty: (s) => emptyRequirement(s),
    Editor: RequirementEditor,
    summary: (i) => (i.data as { description: string }).description,
  },
  {
    kind: "rarity",
    tab: "Rarities",
    singular: "rarity",
    intro: "Rarity levels, in order from most to least common.",
    items: (s) => s.rarities,
    empty: () => emptyRarity(),
    Editor: RarityEditor,
    summary: () => "",
  },
  {
    kind: "cardSet",
    tab: "Sets",
    singular: "set",
    intro:
      "Groups of cards you release together, each with its own symbol. Give card types a Set field to put cards in a set, draw the symbol with a template's Set symbol, and make a card pack that draws from a set on the Card packs tab. Rename \"Set\" under Rules, Your game's words.",
    items: (s) => s.cardSets ?? [],
    empty: () => emptyCardSet(),
    Editor: CardSetEditor,
    summary: (i) => (i.data as { code?: string }).code ?? "",
    Extra: SetFieldHelper,
  },
];

/** Offers to add a set field to card types that have none. */
function SetFieldHelper({ snap, reload, readOnly }: { snap: SetupSnapshot; reload: () => Promise<void>; readOnly: boolean }) {
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const word = termFor(snap.rules.terms, "cardSet");
  const missing = snap.cardTypes.filter((t) => !t.data.fields.some((f) => f.kind === "cardSet"));
  if (missing.length === 0) return null;
  const all = missing.length === snap.cardTypes.length;
  async function addFields() {
    setBusy(true);
    setError(null);
    try {
      for (const t of missing) {
        const taken = new Set(t.data.fields.map((f) => f.id));
        const base = slugify(word, "set");
        let id = base;
        for (let n = 2; taken.has(id); n++) id = `${base}_${n}`;
        await api.saveSetupItem("cardType", { id: t.id, name: t.name, data: { ...t.data, fields: [...t.data.fields, { id, label: word, kind: "cardSet" }] } });
      }
      await reload();
    } catch (e) {
      setError(errorMessage(e));
      setBusy(false);
    }
  }
  return (
    <div className="notice notice-info small" style={{ flexDirection: "column", alignItems: "flex-start" }} data-testid="set-field-helper">
      <span>
        {all ? "No card type has a" : `${missing.map((t) => t.name).join(", ")} ${missing.length === 1 ? "has" : "have"} no`} {word} field yet, so {all ? "no card can" : "those cards can't"}{" "}
        be put in a {word.toLowerCase()} yet.
      </span>
      <button type="button" disabled={readOnly || busy} onClick={() => void addFields()}>
        Add a {word} field to {missing.length === 1 ? missing[0].name : `${missing.length} card types`}
      </button>
      {error && <span className="error">{error}</span>}
    </div>
  );
}

export function GameSetup() {
  const { project } = useApp();
  const [snap, setSnap] = useState<SetupSnapshot | null>(null);
  const [assets, setAssets] = useState<Asset[]>([]);
  useAssetsRefresh(setAssets);
  const [version, setVersion] = useState(0);
  // `?tab=keyword&item=<id>` opens a section, and an item in it.
  const [params] = useSearchParams();
  const wantedTab = params.get("tab") as Tab | null;
  const wantedItem = params.get("item");
  // Changes on every visit, so asking for the same item again works too.
  const visit = useLocation().key;
  const [tab, setTab] = useState<Tab>("cardType");
  useEffect(() => {
    if (wantedTab && (wantedTab === "tags" || wantedTab === "rules" || KINDS.some((k) => k.kind === wantedTab))) setTab(wantedTab);
  }, [wantedTab, visit]);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<ReactNode>(null);
  const [confirmRemoveDemo, setConfirmRemoveDemo] = useState(false);
  const [confirmKeepDemo, setConfirmKeepDemo] = useState(false);
  const [importing, setImporting] = useState<{ file: string; preview: RulesetPreview } | null>(null);
  const [demoUpdate, setDemoUpdate] = useState<DemoUpdateCheck | null>(null);
  const [demoPlan, setDemoPlan] = useState<UpdatePlan | null>(null);
  const [demoSnoozed, setDemoSnoozed] = useState(false);

  const reload = useCallback(async () => {
    try {
      const [s, a] = await Promise.all([api.getSetup(), api.listAssets()]);
      setSnap(s);
      setAssets(a);
      setVersion((v) => v + 1);
    } catch (e) {
      setError(errorMessage(e));
    }
  }, []);

  useEffect(() => {
    if (project) void reload();
  }, [project, reload]);

  // Newer demo content is only ever offered; nothing changes unless the person asks.
  const checkDemoUpdate = useCallback(async () => {
    try {
      setDemoUpdate(await api.demoUpdateCheck());
    } catch {
      setDemoUpdate(null);
    }
  }, []);
  const projectId = project?.summary.id;
  useEffect(() => {
    if (!projectId) return;
    void checkDemoUpdate();
  }, [projectId, checkDemoUpdate]);
  const snoozeKey = demoUpdate?.available && projectId ? `cardforge.demoUpdate.notNow.${projectId}` : null;
  useEffect(() => {
    setDemoSnoozed(!!snoozeKey && localStorage.getItem(snoozeKey) === demoUpdate?.appVersion);
  }, [snoozeKey, demoUpdate?.appVersion]);

  if (!project) return <Navigate to="/projects" replace />;
  const readOnly = project.readOnly;
  const hasDemo =
    !!snap && [snap.cardTypes, snap.elements, snap.resources, snap.keywords, snap.requirements, snap.rarities, snap.visualEffects, snap.aiOpponents].some((l) => l.some((i) => i.isDemo));

  async function addDemo() {
    setError(null);
    try {
      const r = await api.addDemoContent();
      await reload();
      void checkDemoUpdate();
      setNotice(
        r.added.length || r.cardsAdded
          ? `Added ${r.added.length} demo setup items and ${r.cardsAdded} demo cards. ${r.rules}`
          : "The demo content is already in this project.",
      );
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  async function keepDemo() {
    setConfirmKeepDemo(false);
    setError(null);
    try {
      const r = await api.promoteDemoContent(true);
      await reload();
      void checkDemoUpdate();
      setNotice(
        `Kept the demo content as your own: ${r.items} setup items, ${r.cards} cards and ${r.decks} decks${r.rules ? ", and the game rules" : ""}. They are no longer marked Demo.`,
      );
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  async function removeDemo() {
    setConfirmRemoveDemo(false);
    setError(null);
    try {
      const r = await api.removeDemoContent(true);
      await reload();
      void checkDemoUpdate();
      setNotice(
        <>
          Removed {r.removed.length} demo items{r.rulesRemoved ? " and the demo game rules" : ""}.
          {r.kept.length > 0 && <> Kept because your own content uses them: {r.kept.join(", ")}.</>}
        </>,
      );
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  async function reviewDemoUpdate() {
    setError(null);
    try {
      setDemoPlan(await api.planDemoUpdate());
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  function demoNotNow() {
    if (snoozeKey && demoUpdate) localStorage.setItem(snoozeKey, demoUpdate.appVersion);
    setDemoSnoozed(true);
  }

  async function exportRuleset() {
    setError(null);
    try {
      const dest = await dialogs.saveRuleset(`${project!.summary.name} rules.json`);
      if (dest) {
        await api.exportRuleset(dest);
        setNotice(`Rule set exported to ${dest}.`);
      }
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  async function startImport() {
    setError(null);
    try {
      const file = await dialogs.pickRuleset();
      if (file) setImporting({ file, preview: await api.previewRuleset(file) });
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  return (
    <>
      <PageHeader
        title="Game setup"
        subtitle="Define the building blocks of your game. Items marked Demo are examples you can edit or remove."
        actions={
          <>
            <button onClick={() => void addDemo()} disabled={readOnly}>
              Add demo content
            </button>
            {demoUpdate?.available && (
              <button onClick={() => void reviewDemoUpdate()} disabled={readOnly}>
                Update demo content…
              </button>
            )}
            <button onClick={() => setConfirmKeepDemo(true)} disabled={readOnly || !hasDemo}>
              Keep demo content…
            </button>
            <button onClick={() => setConfirmRemoveDemo(true)} disabled={readOnly || !hasDemo}>
              Remove demo content
            </button>
            <button onClick={() => void exportRuleset()}>Export rule set…</button>
            <button onClick={() => void startImport()} disabled={readOnly}>
              Import rule set…
            </button>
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
      {demoUpdate?.available && !demoSnoozed && !readOnly && (
        <Notice kind="info" onDismiss={demoNotNow}>
          This version of Homebrew has newer demo content ({demoUpdate.changes} {demoUpdate.changes === 1 ? "change" : "changes"}). Updating is optional
          and only changes demo items you haven&apos;t edited.{" "}
          <button className="link" onClick={() => void reviewDemoUpdate()}>
            Review the update…
          </button>{" "}
          <button className="link" onClick={demoNotNow}>
            Not now
          </button>
        </Notice>
      )}
      {snap && snap.problems.length > 0 && (
        <Notice kind="warning">
          The setup needs attention:
          <ul>
            {snap.problems.map((p, i) => (
              <li key={i}>
                {p.source}: {p.message}
              </li>
            ))}
          </ul>
        </Notice>
      )}

      <div className="tabs" role="tablist" aria-label="Setup sections">
        {KINDS.map((k) => named(k, snap)).map((k) => (
          <button key={k.kind} role="tab" aria-selected={tab === k.kind} className={tab === k.kind ? "active" : ""} onClick={() => setTab(k.kind)}>
            {k.tab}
            {snap && <span className="count">{k.items(snap).length}</span>}
          </button>
        ))}
        <button role="tab" aria-selected={tab === "tags"} className={tab === "tags" ? "active" : ""} onClick={() => setTab("tags")}>
          Tags
        </button>
        <button role="tab" aria-selected={tab === "style"} className={tab === "style" ? "active" : ""} onClick={() => setTab("style")}>
          Style
        </button>
        <button role="tab" aria-selected={tab === "rules"} className={tab === "rules" ? "active" : ""} onClick={() => setTab("rules")}>
          Rules
        </button>
      </div>

      {!snap && !error && <p className="muted">Loading…</p>}
      {snap && tab === "tags" && <TagsEditor key={version} snap={snap} onSaved={reload} disabled={readOnly} />}
      {snap && tab === "style" && (
        <StyleEditor
          key={version}
          snap={snap}
          assets={assets}
          onSaved={async () => {
            await reload();
            setNotice("Style saved. Everything that uses it has changed.");
          }}
          disabled={readOnly}
        />
      )}
      {snap && tab === "rules" && (
        <section className="panel" role="tabpanel" aria-label="Rules">
          <RulesEditor key={version} snap={snap} assets={assets} onSaved={reload} disabled={readOnly} />
        </section>
      )}
      {snap &&
        KINDS.filter((k) => k.kind === tab).map((k) => (
          <ItemTab key={`${k.kind}-${version}-${wantedTab === k.kind && wantedItem ? visit : ""}`} initial={wantedTab === k.kind ? wantedItem : null} config={named(k, snap)} snap={snap} assets={assets} reload={reload} readOnly={readOnly} />
        ))}

      {demoPlan && (
        <UpdateWizard
          demo
          plan={demoPlan}
          onClose={() => setDemoPlan(null)}
          onUpdated={() => {
            void reload();
            void checkDemoUpdate();
          }}
        />
      )}
      {confirmKeepDemo && (
        <ConfirmDialog
          title="Keep demo content"
          confirmLabel="Keep it as my own"
          message={
            <p>
              Every demo item, card and deck becomes ordinary content of this project, including the ones you haven&apos;t changed. They lose the Demo
              mark, so Remove demo content will no longer remove them and demo updates in later versions of Homebrew will no longer change them.
            </p>
          }
          onConfirm={() => void keepDemo()}
          onCancel={() => setConfirmKeepDemo(false)}
        />
      )}
      {confirmRemoveDemo && (
        <ConfirmDialog
          title="Remove demo content"
          danger
          confirmLabel="Remove demo content"
          message={
            <p>
              This removes the demo cards and every demo setup item that your own content does not use. Demo items you have edited are yours now and are
              kept. Removed items are recorded in the project&apos;s audit log, and you can add the demo content again at any time.
            </p>
          }
          onConfirm={() => void removeDemo()}
          onCancel={() => setConfirmRemoveDemo(false)}
        />
      )}
      {importing && (
        <ImportModal
          file={importing.file}
          preview={importing.preview}
          rulesConfigured={snap?.rulesConfigured ?? false}
          onClose={() => setImporting(null)}
          onDone={async (r) => {
            setImporting(null);
            await reload();
            setNotice(
              <>
                Imported {r.added.length} items{r.replaced.length ? `, replaced ${r.replaced.length}` : ""}. {r.rules}
                {r.keptExisting.length > 0 && <> Already in this project, kept as they are: {r.keptExisting.join(", ")}.</>}
                {r.warnings.length > 0 && <> {r.warnings.join(" ")}</>}
              </>,
            );
          }}
        />
      )}
    </>
  );
}

function ImportModal({
  file,
  preview,
  rulesConfigured,
  onClose,
  onDone,
}: {
  file: string;
  preview: RulesetPreview;
  rulesConfigured: boolean;
  onClose: () => void;
  onDone: (r: RulesetImportReport) => Promise<void>;
}) {
  const [opts, setOpts] = useState<RulesetImportOptions>({ replaceExisting: false, includeRules: true, replaceRules: false });
  const [error, setError] = useState<string | null>(null);
  const replacing = opts.replaceExisting || opts.replaceRules;
  async function run() {
    setError(null);
    try {
      await onDone(await api.importRuleset(file, opts, replacing));
    } catch (e) {
      setError(errorMessage(e));
    }
  }
  return (
    <Modal title="Import rule set" onClose={onClose}>
      <div className="stack">
        <p>
          <strong>{preview.name || "Unnamed rule set"}</strong> with {preview.itemCount} items{preview.hasRules ? " and game rules" : ""}.
        </p>
        <p className="muted small">Items with the same name as one in this project are not duplicated; the existing one is used.</p>
        {preview.hasRules && !rulesConfigured && <Check label="Import the game rules" checked={opts.includeRules} onChange={(includeRules) => setOpts({ ...opts, includeRules })} />}
        {preview.hasRules && rulesConfigured && (
          <Check label="Replace this project's game rules" checked={opts.replaceRules} onChange={(replaceRules) => setOpts({ ...opts, replaceRules })} />
        )}
        <Check label="Replace items that came from this same rule set before" checked={opts.replaceExisting} onChange={(replaceExisting) => setOpts({ ...opts, replaceExisting })} />
        {replacing && <Notice kind="warning">Replacing overwrites your current versions of those items. Make a backup first if you may want them back.</Notice>}
        {error && <Notice kind="error">{error}</Notice>}
        <div className="modal-actions">
          <button onClick={onClose}>Cancel</button>
          <button className={replacing ? "danger" : "primary"} onClick={() => void run()}>
            {replacing ? "Import and replace" : "Import"}
          </button>
        </div>
      </div>
    </Modal>
  );
}

function ItemTab({ initial, config, snap, assets, reload, readOnly }: { initial: string | null; config: KindConfig; snap: SetupSnapshot; assets: Asset[]; reload: () => Promise<void>; readOnly: boolean }) {
  const items = config.items(snap);
  const [selected, setSelected] = useState<string | "new" | null>((items.find((i) => i.id === initial) ?? items[0])?.id ?? null);
  const current = selected && selected !== "new" ? items.find((i) => i.id === selected) ?? null : null;
  const [name, setName] = useState(current?.name ?? "");
  const [data, setData] = useState<unknown>(current?.data ?? null);
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState(false);
  const [deleting, setDeleting] = useState<{ item: SetupItem; usages: Usage[] } | null>(null);
  const [order, setOrder] = useState(items.map((i) => i.id));

  function select(id: string | "new") {
    setSelected(id);
    setError(null);
    setSaved(false);
    if (id === "new") {
      setName("");
      setData(config.empty(snap));
    } else {
      const it = items.find((i) => i.id === id)!;
      setName(it.name);
      setData(it.data);
    }
  }

  const dirty = selected === "new" || (current && (name !== current.name || JSON.stringify(data) !== JSON.stringify(current.data)));
  useUnsaved(dirty);

  async function save() {
    setError(null);
    try {
      const it = await api.saveSetupItem(config.kind, { id: selected === "new" ? null : selected, name, data });
      // Reloading remounts this tab; remember which item to show.
      sessionStorage.setItem(`setup-selected-${config.kind}`, it.id);
      await reload();
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  useEffect(() => {
    const remembered = sessionStorage.getItem(`setup-selected-${config.kind}`);
    if (remembered && items.some((i) => i.id === remembered)) {
      sessionStorage.removeItem(`setup-selected-${config.kind}`);
      select(remembered);
      setSaved(true);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  async function askDelete(item: SetupItem) {
    setError(null);
    try {
      setDeleting({ item, usages: await api.setupItemUsages(config.kind, item.id) });
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  async function confirmDelete() {
    const d = deleting!;
    setDeleting(null);
    try {
      await api.deleteSetupItem(config.kind, d.item.id, true);
      await reload();
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  async function move(from: number, to: number) {
    const next = moveItem(order, from, to);
    setOrder(next);
    try {
      await api.reorderSetupItems(config.kind, next);
      await reload();
    } catch (e) {
      setError(errorMessage(e));
    }
  }

  const blocking = deleting?.usages.filter((u) => u.blocking) ?? [];
  const soft = deleting?.usages.filter((u) => !u.blocking) ?? [];
  const sorted = order.map((id) => items.find((i) => i.id === id)).filter((i): i is SetupItem => !!i);

  return (
    <section className="split" role="tabpanel" aria-label={config.tab}>
      <div className="panel list-panel">
        <div className="panel-head">
          <h2>{config.tab}</h2>
          <button className="primary" onClick={() => select("new")} disabled={readOnly}>
            New {config.singular}
          </button>
        </div>
        <p className="muted small">{config.intro}</p>
        {config.Extra && <config.Extra snap={snap} reload={reload} readOnly={readOnly} />}
        {items.length === 0 && <p className="muted">None yet. Create one, or add the demo content to see examples.</p>}
        <ul className="item-list" aria-label={`${config.tab} list`}>
          {sorted.map((it, i) => (
            <li key={it.id} className={selected === it.id ? "selected" : ""}>
              <button className="item-button" onClick={() => select(it.id)}>
                <strong>{it.name}</strong>
                {it.isDemo && <span className="badge">Demo</span>}
                <small className="muted">{config.summary(it, snap)}</small>
              </button>
              <MoveButtons index={i} length={sorted.length} onMove={(a, b) => void move(a, b)} label={it.name} disabled={readOnly} />
            </li>
          ))}
        </ul>
      </div>
      <div className="panel editor-panel">
        {selected === null && <p className="muted">Select an item to edit it.</p>}
        {selected !== null && data !== null && (
          <form
            className="stack"
            onSubmit={(e) => {
              e.preventDefault();
              void save();
            }}
          >
            <div className="panel-head">
              <h2>{selected === "new" ? `New ${config.singular}` : name || current?.name}</h2>
              {current?.isDemo && <span className="badge">Demo: editing makes it yours</span>}
            </div>
            <label>
              Name
              <input value={name} onChange={(e) => setName(e.target.value)} maxLength={60} disabled={readOnly} required />
            </label>
            <config.Editor data={data} onChange={(d: unknown) => setData(d)} snap={snap} assets={assets} selfId={current?.id ?? null} disabled={readOnly} />
            {error && <Notice kind="error">{error}</Notice>}
            {saved && !dirty && <Notice kind="success">Saved.</Notice>}
            <div className="actions sticky-actions">
              <button type="submit" className="primary" disabled={readOnly || !dirty}>
                {selected === "new" ? `Create ${config.singular}` : "Save"}
              </button>
              {current && (
                <button type="button" disabled={readOnly || !dirty} onClick={() => select(current.id)}>
                  Discard changes
                </button>
              )}
              {current && (
                <button type="button" className="danger-text" disabled={readOnly} onClick={() => void askDelete(current)}>
                  Delete
                </button>
              )}
            </div>
          </form>
        )}
      </div>
      {deleting && blocking.length > 0 && (
        <Modal title={`Can't delete "${deleting.item.name}"`} onClose={() => setDeleting(null)}>
          <p>It is still used by:</p>
          <ul>
            {blocking.map((u, i) => (
              <li key={i}>
                {u.sourceKind === "rules" ? "Game rules" : u.sourceName} <span className="muted">({u.detail})</span>
              </li>
            ))}
          </ul>
          <p className="muted small">Remove those uses first, then delete it.</p>
          <div className="modal-actions">
            <button onClick={() => setDeleting(null)}>Close</button>
          </div>
        </Modal>
      )}
      {deleting && blocking.length === 0 && (
        <ConfirmDialog
          title={`Delete "${deleting.item.name}"?`}
          danger
          confirmLabel="Delete"
          message={
            <>
              <p>The deleted {config.singular} is recorded in the project&apos;s audit log.</p>
              {soft.length > 0 && <p>These references to it will be removed: {soft.map((u) => `${u.sourceName} (${u.detail})`).join(", ")}.</p>}
            </>
          }
          onConfirm={() => void confirmDelete()}
          onCancel={() => setDeleting(null)}
        />
      )}
    </section>
  );
}
