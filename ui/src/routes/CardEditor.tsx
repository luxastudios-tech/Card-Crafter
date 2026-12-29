// Create or edit one card. The form is built from the card type's fields.
import { useEffect, useMemo, useRef, useState, type FormEvent } from "react";
import { Link, Navigate, useLocation, useNavigate, useParams, useSearchParams } from "react-router-dom";
import { api, errorMessage } from "../api/client";
import type { Asset, Card, CardTypeData, CardVisuals, FieldDef, FieldKind, GeneratedNotes, LayoutOverride, ParkedValue, SetupItem, SetupSnapshot } from "../api/types";
import { CARD_AUTO_TEXT_KEY, CARD_BACK_KEY, CARD_KEPT_OUT_KEY, CARD_LEADER_KEY, CARD_LIVING_KEY, CARD_VERSIONS_KEY, CARD_VISUALS_KEY, type CardBackSide, type CardVersion, type LeaderStats } from "../api/types";
import { BackSideSection, backProblems } from "../cards/BackSideSection";
import { backDefaultTemplate, backOf, backSideCard } from "../render/back";
import { livingOf } from "../render/living";
import { versionCard, versionSideId, versionsOf } from "../render/versions";
import { LivingArtSection } from "../cards/LivingArtSection";
import { VersionsSection, versionProblems } from "../cards/VersionsSection";
import { LeaderStatsSection, tidyLeaderStats } from "../cards/LeaderStatsSection";
import { CardEffectsTab, cardAbilities } from "../vfx/CardEffectsTab";
import { CardPreview } from "../cards/CardPreview";
import { AutoTextSwitch, isAutoText, useAutoText } from "../cards/AutoTextFields";
import { autoTextOf } from "../cards/autoText";
import { FieldInput, fieldProblem } from "../cards/FieldInput";
import { Notice, PageHeader } from "../components/ui";
import { CardHistoryDialog } from "../cards/CardHistoryDialog";
import { TrashCardsDialog } from "../cards/TrashCardsDialog";
import { useAssetsRefresh } from "../components/ImageSelect";
import { CardFindings, FindingsOf, useCardFindings } from "../effects/checker";
import { formatFieldValue, nameOf } from "../setup/format";
import { useApp } from "../state/AppContext";
import { CardNotesPanel } from "../studio/CardNotesPanel";
import { WhereUsed } from "../studio/WhereUsed";
import { useUnsaved } from "../studio/unsaved";

type Values = Record<string, unknown>;

export type CardTab = "overview" | "config" | "designer" | "effects";
const TABS: { id: CardTab; label: string }[] = [
  { id: "overview", label: "Overview" },
  { id: "config", label: "Card configuration" },
  { id: "designer", label: "Designer" },
  { id: "effects", label: "Effects" },
];

/** Fields shown on the Overview tab; the rest are in Card configuration. */
const ADVANCED_KINDS: FieldKind[] = ["abilities", "requirements", "keywords", "tags"];

function isEmpty(v: unknown) {
  return v === undefined || v === null || v === "" || (Array.isArray(v) && v.length === 0);
}

function defaults(ty: SetupItem<CardTypeData> | undefined): Values {
  const out: Values = {};
  ty?.data.fields.forEach((f) => {
    if (f.default !== undefined) out[f.id] = f.default;
  });
  return out;
}

/** What belongs to a card whatever its type: visual effects, leader stats, versions, the back side and being kept out of decks. */
const ANY_TYPE_KEYS = new Set<string>([CARD_VISUALS_KEY, CARD_LEADER_KEY, CARD_BACK_KEY, CARD_VERSIONS_KEY, CARD_KEPT_OUT_KEY]);

/** Values that survive a type change: same key, same kind and multiplicity. */
function carryOver(values: Values, from: SetupItem<CardTypeData> | undefined, to: SetupItem<CardTypeData>) {
  const kept: Values = {};
  const dropped: string[] = [];
  for (const [k, v] of Object.entries(values)) {
    if (isEmpty(v)) continue;
    if (ANY_TYPE_KEYS.has(k)) {
      kept[k] = v;
      continue;
    }
    if (k === CARD_LIVING_KEY) {
      const same = Object.entries(livingOf(values)).filter(([id]) => to.data.fields.some((f) => f.id === id && f.kind === "image"));
      if (same.length) kept[k] = Object.fromEntries(same);
      continue;
    }
    if (k === CARD_AUTO_TEXT_KEY) {
      if (to.data.fields.some((f) => f.id === autoTextOf(values)?.field && f.kind === "longText")) kept[k] = v;
      continue;
    }
    const old = from?.data.fields.find((f) => f.id === k);
    const next = to.data.fields.find((f) => f.id === k);
    if (next && (!old || (old.kind === next.kind && !!old.multiple === !!next.multiple))) kept[k] = v;
    else if (next && old && old.kind === next.kind && (next.kind === "element" || next.kind === "choice")) {
      // One value <-> a list: convert when nothing is lost.
      if (next.multiple) kept[k] = Array.isArray(v) ? v : [v];
      else if (!Array.isArray(v) || v.length === 1) kept[k] = Array.isArray(v) ? v[0] : v;
      else dropped.push(old.label);
    } else dropped.push(old?.label ?? k);
  }
  return { kept, dropped };
}

function parkedText(p: ParkedValue, snap: SetupSnapshot): string {
  const from = snap.cardTypes.find((t) => t.id === p.fromTypeId);
  const field = from?.data.fields.find((f) => f.label === p.label);
  if (field) return formatFieldValue(field, p.value, snap) || "(empty)";
  return typeof p.value === "string" ? p.value : JSON.stringify(p.value);
}

export function CardEditor() {
  const { project } = useApp();
  const { id } = useParams();
  const [search] = useSearchParams();
  const navigate = useNavigate();
  const isNew = !id;
  /** Values another screen gave a new card to start with (the set planner). */
  const { state } = useLocation();
  const given = (state as { values?: Values } | null)?.values;

  const [snap, setSnap] = useState<SetupSnapshot | null>(null);
  const [assets, setAssets] = useState<Asset[]>([]);
  // An icon uploaded from the text toolbar is drawn once the setup knows its file name.
  useAssetsRefresh((a) => {
    setAssets(a);
    api.getSetup().then(setSnap, () => undefined);
  });
  const [card, setCard] = useState<Card | null>(null);
  const [typeId, setTypeId] = useState("");
  const [name, setName] = useState("");
  const [typed, setValues] = useState<Values>({});
  const [parked, setParked] = useState<Record<string, ParkedValue>>({});
  const [dropped, setDropped] = useState<string[]>([]);
  const [touched, setTouched] = useState(false);
  useUnsaved(touched);
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState<string | null>(null);
  const [confirmTrash, setConfirmTrash] = useState(false);
  const [showHistory, setShowHistory] = useState(false);
  const trashIds = useMemo(() => (card ? [card.id] : []), [card]);
  const [templateChoice, setTemplateChoice] = useState<string | null>(null);
  const [layout, setLayout] = useState<Record<string, LayoutOverride>>({});
  const [reload, setReload] = useState(0);
  /** Card packs: the card is in every player's collection from the start. */
  const [unlockedDefault, setUnlockedDefault] = useState(true);
  /** The "own stats as a leader" checkbox (kept while its numbers are blank). */
  const [leaderOn, setLeaderOn] = useState(false);
  /** Which side the preview shows. */
  const [side, setSide] = useState<"front" | "back" | `v:${string}`>("front");
  const tabParam = search.get("tab") as CardTab | null;
  const [tab, setTab] = useState<CardTab>(TABS.some((t) => t.id === tabParam) ? tabParam! : "overview");

  useEffect(() => {
    if (!project) return;
    let cancelled = false;
    (async () => {
      try {
        const [s, a] = await Promise.all([api.getSetup(), api.listAssets()]);
        if (cancelled) return;
        setSnap(s);
        setAssets(a);
        if (id) {
          const c = await api.getCard(id);
          if (cancelled) return;
          setCard(c);
          setTypeId(c.cardTypeId);
          setName(c.name);
          setValues(c.values);
          setLeaderOn(c.values[CARD_LEADER_KEY] !== undefined);
          setParked(c.parked ?? {});
          setTemplateChoice(c.templateId);
          setLayout(c.layout ?? {});
          setUnlockedDefault(!(s.rules.packs?.lockedCards ?? []).includes(c.id));
        } else {
          const t = s.cardTypes.find((x) => x.id === search.get("type")) ?? s.cardTypes[0];
          setCard(null);
          setTypeId(t?.id ?? "");
          setName("");
          setValues({ ...defaults(t), ...given });
          setLeaderOn(false);
          setParked({});
          setTemplateChoice(null);
          setLayout({});
          setUnlockedDefault(true);
        }
        setDropped([]);
        setTouched(false);
        setSide("front");
      } catch (e) {
        setError(errorMessage(e));
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [project, id, search, reload, given]);

  /** The values while the card still had its saved type (see `changeType`). */
  const ownFields = useRef<Values>({});
  const type = snap?.cardTypes.find((t) => t.id === typeId);
  /** The card's values, with a text that follows the abilities written anew. */
  const write = useAutoText(snap);
  const values = useMemo(() => write(typed, typeId), [write, typed, typeId]);
  const findings = useCardFindings(project?.summary.id, tab === "config" && !!type, { id: card?.id ?? "", cardTypeId: typeId, name, values });
  const problems = useMemo(() => {
    const out: Record<string, string> = {};
    type?.data.fields.forEach((f) => {
      const p = fieldProblem(f, values[f.id]);
      if (p) out[f.id] = p;
    });
    const b = backOf(values);
    if (b && snap) for (const [k, p] of Object.entries(backProblems(b, typeId, snap))) out[`back:${k}`] = p;
    if (snap) versionProblems(versionsOf(values), type).forEach((p, i) => (out[`version:${i}`] = p));
    return out;
  }, [type, values, typeId, snap]);

  if (!project) return <Navigate to="/projects" replace />;
  if (!snap) return error ? <Notice kind="error">{error}</Notice> : <p className="muted">Loading…</p>;
  if (snap.cardTypes.length === 0)
    return (
      <>
        <PageHeader title="New card" />
        <Notice kind="info">
          Create a card type in <Link to="/setup">Game setup</Link> first. Card types decide which fields a card has.
        </Notice>
      </>
    );

  const readOnly = project.readOnly || !!card?.deletedAt;
  const changeType = (next: string) => {
    const to = snap.cardTypes.find((t) => t.id === next);
    if (!to) return;
    const from = snap.cardTypes.find((t) => t.id === (card?.cardTypeId ?? typeId));
    // Going through other types and back brings the fields of the card's own type back, unsaved changes included.
    if (card && typeId === card.cardTypeId) ownFields.current = values;
    const base = card
      ? Object.fromEntries([...Object.entries(ownFields.current).filter(([k]) => !ANY_TYPE_KEYS.has(k)), ...Object.entries(values).filter(([k]) => ANY_TYPE_KEYS.has(k))])
      : values;
    const { kept, dropped } = carryOver(base, from, to);
    setTypeId(next);
    setValues(card ? kept : { ...defaults(to), ...kept });
    setDropped(card && next !== card.cardTypeId ? dropped : []);
    setTouched(true);
  };

  const packsOn = !!snap.rules.packs?.enabled;
  const leaderRule = snap.rules.deck.leader;
  const leaderStatsShown = !!leaderRule?.leaderStats;
  const keptOutByType = !!type?.data.restrictions?.keptOut;
  const leaderStats = values[CARD_LEADER_KEY] as LeaderStats | undefined;

  // The back side (double-sided cards): stored in the values under $back.
  const storedBack = values[CARD_BACK_KEY] as CardBackSide | undefined;
  const back = backOf(values);
  const setBack = (patch: Partial<CardBackSide>) => {
    setValues({ ...values, [CARD_BACK_KEY]: { ...(storedBack ?? { mode: "info", values: {} }), ...patch } });
    setTouched(true);
  };
  const toggleBack = (on: boolean) => {
    if (on) setBack({ enabled: undefined });
    else {
      if (storedBack) setBack({ enabled: false });
      setSide("front");
    }
  };
  // Alternate versions: stored in the values under $versions.
  const versions = versionsOf(values);
  const setVersions = (list: CardVersion[]) => {
    const next = { ...values };
    if (list.length) next[CARD_VERSIONS_KEY] = list;
    else delete next[CARD_VERSIONS_KEY];
    setValues(next);
    setTouched(true);
  };
  const version = side.startsWith("v:") ? versions.find((v) => side === `v:${v.id}`) : undefined;
  const setVersion = (patch: Partial<CardVersion>) => version && setVersions(versions.map((v) => (v.id === version.id ? { ...v, ...patch } : v)));
  const showBack = side === "back" && !!back;
  const draftCard: Card = { ...(card ?? { id: "", isDemo: false, parked: {}, deletedAt: null, createdAt: "", updatedAt: "", templateId: null, templateVersion: null, layout: {} }), cardTypeId: typeId, name, values };
  const backDraft = back ? backSideCard(draftCard, snap) : null;
  const savedBack = card && back ? backSideCard(card, snap) : null;

  /** Card packs: keep the rules' locked-card list in step with the checkbox. */
  async function saveUnlocked(cardId: string) {
    if (!packsOn) return;
    const fresh = await api.getSetup();
    const packs = fresh.rules.packs ?? { enabled: false };
    const list = packs.lockedCards ?? [];
    if (list.includes(cardId) === !unlockedDefault) return;
    const lockedCards = unlockedDefault ? list.filter((x) => x !== cardId) : [...list, cardId];
    await api.saveRules({ ...fresh.rules, packs: { ...packs, lockedCards } });
  }

  /** The form as the card was saved. */
  function show(c: Card) {
    setCard(c);
    setTypeId(c.cardTypeId);
    setName(c.name);
    setValues(c.values);
    if (c.values[CARD_LEADER_KEY] !== undefined) setLeaderOn(true);
    setParked(c.parked ?? {});
    setTemplateChoice(c.templateId);
    setLayout(c.layout ?? {});
    setDropped([]);
    setTouched(false);
  }

  async function save(e: FormEvent | null, then: "stay" | "new") {
    e?.preventDefault();
    setError(null);
    setSaved(null);
    if (Object.keys(problems).length > 0 || !name.trim()) {
      setError(!name.trim() ? "The card needs a name." : "Fix the highlighted fields first.");
      return;
    }
    try {
      const clean = Object.fromEntries(Object.entries(values).filter(([, v]) => !isEmpty(v) || Array.isArray(v)));
      // Leader stats: saved only while the checkbox is on (and only when the
      // game shows the section; otherwise saved stats are kept as they are).
      if (leaderStatsShown) {
        const ls = leaderOn ? tidyLeaderStats((values[CARD_LEADER_KEY] as LeaderStats | undefined) ?? {}) : undefined;
        if (ls) clean[CARD_LEADER_KEY] = ls;
        else delete clean[CARD_LEADER_KEY];
      }
      const out = await api.saveCard({ id: card?.id ?? null, cardTypeId: typeId, name, values: clean, parked: card ? parked : null, templateId: templateChoice, layout });
      await saveUnlocked(out.id);
      if (then === "new") {
        setSaved(`Saved "${out.name}".`);
        navigate(`/cards/new?type=${typeId}&after=${out.id}`);
      } else if (isNew) {
        navigate(`/cards/${out.id}`, { replace: true });
      } else {
        show(out);
        setSaved("Saved.");
      }
    } catch (err) {
      setError(errorMessage(err));
    }
  }

  async function duplicate() {
    try {
      const [copy] = await api.duplicateCards([card!.id]);
      navigate(`/cards/${copy.id}`);
    } catch (e) {
      setError(errorMessage(e));
    }
  }


  const putBack = (key: string, field: FieldDef) => {
    setValues({ ...values, [field.id]: parked[key].value });
    const next = { ...parked };
    delete next[key];
    setParked(next);
    setTouched(true);
  };
  const discard = (key: string) => {
    const next = { ...parked };
    delete next[key];
    setParked(next);
    setTouched(true);
  };
  const dirty = touched || isNew;
  const visuals = values[CARD_VISUALS_KEY] as CardVisuals | undefined;
  const basicFields = (type?.data.fields ?? []).filter((f) => !ADVANCED_KINDS.includes(f.kind));
  const fieldBox = (f: FieldDef, help: boolean) => (
    <div key={f.id} className={`field ${f.kind === "longText" || f.kind === "keywords" || f.kind === "requirements" ? "wide" : ""}`}>
      <span className="field-label">
        {f.label}
        {f.required && <span aria-hidden> *</span>}
      </span>
      <FieldInput field={f} value={values[f.id]} snap={snap} assets={assets} disabled={readOnly || isAutoText(f, values)} onChange={(v) => (setValues({ ...values, [f.id]: v }), setTouched(true))} />
      <AutoTextSwitch field={f} type={type} values={values} disabled={readOnly} onChange={(v) => (setValues(v), setTouched(true))} />
      {help && f.help && <small className="muted">{f.help}</small>}
      {problems[f.id] && touched && <small className="error">{problems[f.id]}</small>}
    </div>
  );
  const abilities = cardAbilities(type, values);
  const keywordFields = (type?.data.fields ?? []).filter((f) => f.kind === "keywords");
  const keywordCount = keywordFields.reduce((n, f) => n + (Array.isArray(values[f.id]) ? (values[f.id] as unknown[]).length : values[f.id] ? 1 : 0), 0);
  const innate = (type?.data.keywords ?? []).map((k) => snap.keywords.find((x) => x.id === (typeof k === "string" ? k : k.id))?.name).filter(Boolean);
  const visualCount = visuals ? [visuals.played, visuals.destroyed].filter(Boolean).length + Object.keys(visuals.abilities ?? {}).length + Object.keys(visuals.actions ?? {}).length : 0;
  const summary: [string, string][] = [
    ["Abilities", abilities.length ? abilities.map((a, i) => a.name || `Ability ${i + 1}`).join(", ") : "None"],
    ["Keywords", keywordFields.length ? (keywordCount ? `${keywordCount} set` : "None") : "This card type has no keyword field"],
    ...(innate.length ? ([["Innate keywords", `${innate.join(", ")} (from ${type?.name})`]] as [string, string][]) : []),
    ["Visual effects", visualCount ? `${visualCount} set on this card` : `${type?.name ?? "Card type"} defaults`],
    ...(leaderStatsShown ? ([[`${leaderRule?.label.trim() || "Leader"} stats`, leaderOn ? "On (see Card configuration)" : "Off"]] as [string, string][]) : []),
    ...(versions.length ? ([["Versions", versions.map((v) => v.name || "Unnamed").join(", ")]] as [string, string][]) : []),
    ["Back side", back ? `${back.name?.trim() || name || "Unnamed"} (${back.mode === "face" ? "other side" : "more information"})` : "None"],
  ];
  const nameAndType = (
    <div className="grid-2">
      <label>
        Name
        <input value={name} maxLength={60} disabled={readOnly} onChange={(e) => (setName(e.target.value), setTouched(true))} required aria-invalid={!name.trim() && touched} />
      </label>
      <label>
        Card type
        <select value={typeId} disabled={readOnly} onChange={(e) => changeType(e.target.value)}>
          {snap.cardTypes.map((t) => (
            <option key={t.id} value={t.id}>
              {t.name}
            </option>
          ))}
        </select>
      </label>
    </div>
  );
  const versionDraft = version ? versionCard({ ...draftCard, templateId: templateChoice, layout }, version) : null;
  const savedVersion = card && version ? versionsOf(card.values).find((v) => v.id === version.id) : undefined;
  const sideSwitch = (
    <div className="stack tight back-side-switch">
      <label className="check">
        <input type="checkbox" checked={!!back} disabled={readOnly} onChange={(e) => toggleBack(e.target.checked)} />
        This card has a back side
      </label>
      {back && (
        <div className="segmented" role="group" aria-label="Side shown">
          <button type="button" aria-pressed={!showBack} className={showBack ? "" : "active"} onClick={() => setSide("front")}>
            Front
          </button>
          <button type="button" aria-pressed={side === "back"} className={side === "back" ? "active" : ""} onClick={() => setSide("back")}>
            Back
          </button>
        </div>
      )}
      {versions.length > 0 && !showBack && (
        <label>
          Version shown
          <select value={version?.id ?? ""} onChange={(e) => setSide(e.target.value ? `v:${e.target.value}` : "front")}>
            <option value="">The main card</option>
            {versions.map((v) => (
              <option key={v.id} value={v.id}>
                {v.name || "Unnamed version"}
              </option>
            ))}
          </select>
        </label>
      )}
      {back && tab !== "config" && (
        <button type="button" className="link small" onClick={() => setTab("config")}>
          Fill in the back side in Card configuration
        </button>
      )}
    </div>
  );
  const previewProps =
    showBack && backDraft
      ? {
          snap,
          draft: { name: backDraft.name, cardTypeId: backDraft.cardTypeId, values: backDraft.values },
          card: savedBack,
          templateChoice: back!.templateId ?? null,
          onTemplateChoice: (t: string | null) => setBack({ templateId: t ?? undefined }),
          layout: back!.layout ?? {},
          onLayout: (l: Record<string, LayoutOverride>) => setBack({ layout: l }),
          readOnly,
          onUpdated: () => setReload((n) => n + 1),
          defaultTemplateId: backDefaultTemplate(back!, typeId, snap),
          defaultLabel: "Back default",
          side: "back" as const,
          footer: sideSwitch,
        }
      : version && versionDraft
      ? {
          snap,
          draft: { name, cardTypeId: typeId, values: versionDraft.values },
          // A version with its own template is moved to another template version on its own.
          card: card && savedVersion ? (savedVersion.templateId ? { ...versionCard(card, savedVersion), id: versionSideId(card.id, version.id) } : version.templateId ? null : card) : null,
          templateChoice: version.templateId ?? null,
          onTemplateChoice: (t: string | null) => setVersion({ templateId: t ?? undefined, templateVersion: undefined }),
          layout: versionDraft.layout ?? {},
          onLayout: (l: Record<string, LayoutOverride>) => setVersion({ layout: l }),
          readOnly,
          onUpdated: () => setReload((n) => n + 1),
          defaultTemplateId: templateChoice ?? type?.data.templateId ?? null,
          defaultLabel: "Same as the card",
          versionName: version.name || "without a name",
          footer: sideSwitch,
        }
      : {
          snap,
          draft: { name, cardTypeId: typeId, values },
          card,
          templateChoice,
          onTemplateChoice: (t: string | null) => (setTemplateChoice(t), setTouched(true)),
          layout,
          onLayout: (l: Record<string, LayoutOverride>) => (setLayout(l), setTouched(true)),
          readOnly,
          onUpdated: () => setReload((n) => n + 1),
          footer: sideSwitch,
        };

  return (
    <>
      <PageHeader
        title={isNew ? "New card" : card?.name ?? "Card"}
        subtitle={<Link to="/cards">← Back to cards</Link>}
        actions={
          card && (
            <>
              <button onClick={() => setShowHistory(true)}>History</button>
              <button onClick={() => void duplicate()} disabled={project.readOnly || !!card.deletedAt}>
                Duplicate
              </button>
              <button className="danger-text" onClick={() => setConfirmTrash(true)} disabled={readOnly}>
                Move to trash
              </button>
            </>
          )
        }
      />
      {search.get("after") && isNew && <Notice kind="success">Card saved. Here is a new one of the same type.</Notice>}
      {card?.deletedAt && (
        <Notice kind="warning">
          This card is in the trash. <Link to="/cards/trash">Restore it</Link> to edit it.
        </Notice>
      )}
      {card?.isDemo && <Notice kind="info">This is a demo card. Saving a change makes it your own.</Notice>}
      <div className="tabs card-tabs" role="tablist" aria-label="Card editor">
        {TABS.map((t) => (
          <button key={t.id} type="button" role="tab" aria-selected={tab === t.id} className={tab === t.id ? "active" : ""} onClick={() => setTab(t.id)}>
            {t.label}
          </button>
        ))}
      </div>
      <form className={tab === "designer" ? "stack" : "editor-layout"} onSubmit={(e) => void save(e, "stay")}>
        {tab === "designer" ? (
          <CardPreview {...previewProps} mode="designer" />
        ) : (
          <div className="panel stack card-form" role="tabpanel" aria-label={TABS.find((t) => t.id === tab)?.label}>
            {tab !== "effects" && nameAndType}
            {dropped.length > 0 && (
              <Notice kind="info">
                {type?.name} has no field for: {dropped.join(", ")}. Those values are kept aside on this card when you save, and you can put them back
                later.
              </Notice>
            )}
            {tab === "overview" && (
              <>
                {type?.data.description && <p className="muted small">{type.data.description}</p>}
                <div className="field-grid">{basicFields.map((f) => fieldBox(f, false))}</div>
                {packsOn && (
                  <div className="stack" style={{ gap: 2 }}>
                    <label className="check">
                      <input
                        type="checkbox"
                        checked={unlockedDefault}
                        disabled={readOnly}
                        onChange={(e) => {
                          setUnlockedDefault(e.target.checked);
                          setTouched(true);
                        }}
                      />
                      Unlocked by default
                    </label>
                    <span className="muted small">
                      {unlockedDefault ? "Every player has this card from the start." : "Players have to pull this card from a card pack."} Set up packs under{" "}
                      <Link to="/packs">Card packs</Link>.
                    </span>
                  </div>
                )}
                {Object.keys(parked).length > 0 && (
                  <Notice kind="info">
                    This card has values kept aside after a type change. See them in{" "}
                    <button type="button" className="link" onClick={() => setTab("config")}>
                      Card configuration
                    </button>
                    .
                  </Notice>
                )}
                <dl className="overview-summary" aria-label="Card summary">
                  {summary.map(([k, v]) => (
                    <div key={k} style={{ display: "contents" }}>
                      <dt>{k}</dt>
                      <dd>{v}</dd>
                    </div>
                  ))}
                </dl>
                {card && <WhereUsed cardId={card.id} />}
                {card && <CardNotesPanel cardId={card.id} disabled={project.readOnly} />}
                <p className="muted small">
                  Keywords, abilities, summoning requirements and every other setting are in{" "}
                  <button type="button" className="link" onClick={() => setTab("config")}>
                    Card configuration
                  </button>
                  ; the card&apos;s look in{" "}
                  <button type="button" className="link" onClick={() => setTab("designer")}>
                    Designer
                  </button>
                  ; animations in{" "}
                  <button type="button" className="link" onClick={() => setTab("effects")}>
                    Effects
                  </button>
                  .
                </p>
              </>
            )}
            {tab === "config" && (
              <>
        {type?.data.fields.length === 0 && <p className="muted">This card type has no fields besides the name.</p>}
        <FindingsOf list={findings} back={false}>
        <div className="field-grid">
          {type?.data.fields.map((f) => fieldBox(f, true))}
        </div>
        <CardFindings />
        </FindingsOf>
        <LivingArtSection
          fields={type?.data.fields ?? []}
          values={values}
          assets={assets}
          disabled={readOnly}
          onChange={(v) => {
            setValues(v);
            setTouched(true);
          }}
        />
        {back && (
          <FindingsOf list={findings} back>
            <BackSideSection snap={snap} assets={assets} back={back} frontType={typeId} frontName={name} frontValues={values} disabled={readOnly} touched={touched} onChange={setBack} />
          </FindingsOf>
        )}
        <VersionsSection snap={snap} assets={assets} type={type} values={values} versions={versions} packsOn={packsOn} disabled={readOnly} onChange={setVersions} onShow={(id) => setSide(`v:${id}`)} />
        {leaderStatsShown && (
          <LeaderStatsSection
            snap={snap}
            value={leaderStats}
            on={leaderOn}
            cardId={card?.id}
            disabled={readOnly}
            onToggle={(on) => (setLeaderOn(on), setTouched(true))}
            onChange={(v) => (setValues({ ...values, [CARD_LEADER_KEY]: v }), setTouched(true))}
          />
        )}
        <label className="check" title="For cards that only come up during a match, such as tokens. Abilities can still create them.">
          <input
            type="checkbox"
            checked={keptOutByType || values[CARD_KEPT_OUT_KEY] === true}
            disabled={readOnly || keptOutByType}
            onChange={(e) => {
              const next = { ...values, [CARD_KEPT_OUT_KEY]: true };
              if (!e.target.checked) delete (next as Values)[CARD_KEPT_OUT_KEY];
              setValues(next);
              setTouched(true);
            }}
          />
          Keep this card out of decks and the collection
          {keptOutByType && <span className="muted small"> (set for every {type?.name})</span>}
        </label>
        {type && type.data.requirementIds.length > 0 && (
          <p className="muted small">Every {type.name} must also meet: {type.data.requirementIds.map((r) => nameOf(snap.requirements, r)).join(", ")}.</p>
        )}
        {Object.keys(parked).length > 0 && (
          <fieldset>
            <legend>Kept aside after a type change</legend>
            <table className="table compact">
              <tbody>
                {Object.entries(parked).map(([key, p]) => {
                  const target = type?.data.fields.find((f) => f.id === key.replace(/_\d+$/, "") || f.label === p.label);
                  return (
                    <tr key={key}>
                      <td>
                        <strong>{p.label}</strong> <span className="muted small">from {p.fromTypeName}</span>
                      </td>
                      <td>{parkedText(p, snap)}</td>
                      <td className="nowrap">
                        {target && (
                          <button type="button" className="link" disabled={readOnly} onClick={() => putBack(key, target)}>
                            Put back into {target.label}
                          </button>
                        )}{" "}
                        <button type="button" className="link danger-text" disabled={readOnly} onClick={() => discard(key)}>
                          Discard
                        </button>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </fieldset>
        )}
        {card && <GeneratorNotes cardId={card.id} disabled={readOnly} />}
              </>
            )}
            {tab === "effects" && (
              <CardEffectsTab
                snap={snap}
                type={type}
                values={values}
                value={visuals}
                disabled={readOnly}
                onChange={(v) => {
                  const next = { ...values };
                  if (v) next[CARD_VISUALS_KEY] = v;
                  else delete next[CARD_VISUALS_KEY];
                  setValues(next);
                  setTouched(true);
                }}
              />
            )}
            {tab !== "config" && Object.keys(problems).length > 0 && touched && (
              <Notice kind="warning">
                Some fields need attention in{" "}
                <button type="button" className="link" onClick={() => setTab("config")}>
                  Card configuration
                </button>
                .
              </Notice>
            )}
          </div>
        )}
        {tab !== "designer" && <CardPreview {...previewProps} mode="simple" onOpenDesigner={() => setTab("designer")} />}
        <div className="panel editor-actions">
            {error && <Notice kind="error">{error}</Notice>}
        {saved && !touched && <Notice kind="success">{saved}</Notice>}
        <div className="actions sticky-actions">
          <button type="submit" className="primary" disabled={readOnly || !dirty}>
            {isNew ? "Create card" : "Save"}
          </button>
          <button type="button" disabled={readOnly || !dirty} onClick={() => void save(null, "new")}>
            Save and add another
          </button>
          <button type="button" onClick={() => navigate("/cards")}>
            {dirty && !readOnly ? "Cancel" : "Close"}
          </button>
        </div>
        </div>
      </form>
      {showHistory && card && (
        <CardHistoryDialog
          card={card}
          snap={snap}
          assets={assets}
          dirty={dirty}
          readOnly={readOnly}
          onClose={() => setShowHistory(false)}
          onRestored={(c, message) => {
            show(c);
            setLeaderOn(c.values[CARD_LEADER_KEY] !== undefined);
            setSide("front");
            setError(null);
            setSaved(message);
            setShowHistory(false);
          }}
        />
      )}
      {confirmTrash && (
        <TrashCardsDialog ids={trashIds} title={`Move "${card?.name}" to the trash?`} onCancel={() => setConfirmTrash(false)} onDone={() => navigate("/cards")} />
      )}
    </>
  );
}

/** What the card generator noted on a card it made. Tucked away: only shown
 * on this tab, folded, and never on the card itself. */
function GeneratorNotes({ cardId, disabled }: { cardId: string; disabled: boolean }) {
  const [notes, setNotes] = useState<GeneratedNotes | null>(null);
  useEffect(() => {
    let stale = false;
    Promise.resolve()
      .then(() => api.generatorCardNotes(cardId))
      .then(
      (n) => !stale && setNotes(n),
      () => !stale && setNotes(null),
    );
    return () => {
      stale = true;
    };
  }, [cardId]);
  if (!notes) return null;
  return (
    <details className="generator-notes">
      <summary>
        Generator notes{notes.needsAbility && <span className="badge">Needs ability</span>}
      </summary>
      <div className="small stack">
        <p className="muted">
          Made by the card generator from "{notes.recipe || "Generated"}" (seed {notes.seed}) on {new Date(notes.createdAt).toLocaleString()}, with {notes.budget} power points.
        </p>
        {notes.points.length > 0 && (
          <ul>
            {notes.points.map((p, i) => (
              <li key={i}>
                {p.label}: {p.points}
              </li>
            ))}
          </ul>
        )}
        {notes.needsAbility && (
          <p>
            This card was tagged for a hand-made ability, with {notes.reserved} points kept for it. The tag goes away once the card has an ability of its own.{" "}
            <button
              type="button"
              className="link"
              disabled={disabled}
              onClick={() => api.generatorClearNeedsAbility([cardId]).then(() => setNotes({ ...notes, needsAbility: false }))}
            >
              Clear the tag
            </button>
          </p>
        )}
      </div>
    </details>
  );
}
