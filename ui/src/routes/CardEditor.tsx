// Create or edit one card. The form is built from the card type's fields.
import { useEffect, useMemo, useState, type FormEvent } from "react";
import { Link, Navigate, useNavigate, useParams, useSearchParams } from "react-router-dom";
import { api, errorMessage } from "../api/client";
import type { Asset, Card, CardTypeData, FieldDef, LayoutOverride, ParkedValue, SetupItem, SetupSnapshot } from "../api/types";
import { CardPreview } from "../cards/CardPreview";
import { FieldInput, fieldProblem } from "../cards/FieldInput";
import { ConfirmDialog, Notice, PageHeader } from "../components/ui";
import { useAssetsRefresh } from "../components/ImageSelect";
import { formatFieldValue, nameOf } from "../setup/format";
import { useApp } from "../state/AppContext";

type Values = Record<string, unknown>;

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

/** Values that survive a type change: same key, same kind and multiplicity. */
function carryOver(values: Values, from: SetupItem<CardTypeData> | undefined, to: SetupItem<CardTypeData>) {
  const kept: Values = {};
  const dropped: string[] = [];
  for (const [k, v] of Object.entries(values)) {
    if (isEmpty(v)) continue;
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

  const [snap, setSnap] = useState<SetupSnapshot | null>(null);
  const [assets, setAssets] = useState<Asset[]>([]);
  useAssetsRefresh(setAssets);
  const [card, setCard] = useState<Card | null>(null);
  const [typeId, setTypeId] = useState("");
  const [name, setName] = useState("");
  const [values, setValues] = useState<Values>({});
  const [parked, setParked] = useState<Record<string, ParkedValue>>({});
  const [dropped, setDropped] = useState<string[]>([]);
  const [touched, setTouched] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState<string | null>(null);
  const [confirmTrash, setConfirmTrash] = useState(false);
  const [templateChoice, setTemplateChoice] = useState<string | null>(null);
  const [layout, setLayout] = useState<Record<string, LayoutOverride>>({});
  const [reload, setReload] = useState(0);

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
          setParked(c.parked ?? {});
          setTemplateChoice(c.templateId);
          setLayout(c.layout ?? {});
        } else {
          const t = s.cardTypes.find((x) => x.id === search.get("type")) ?? s.cardTypes[0];
          setCard(null);
          setTypeId(t?.id ?? "");
          setName("");
          setValues(defaults(t));
          setParked({});
          setTemplateChoice(null);
          setLayout({});
        }
        setDropped([]);
        setTouched(false);
      } catch (e) {
        setError(errorMessage(e));
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [project, id, search, reload]);

  const type = snap?.cardTypes.find((t) => t.id === typeId);
  const problems = useMemo(() => {
    const out: Record<string, string> = {};
    type?.data.fields.forEach((f) => {
      const p = fieldProblem(f, values[f.id]);
      if (p) out[f.id] = p;
    });
    return out;
  }, [type, values]);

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
    const base = card ? card.values : values;
    const { kept, dropped } = carryOver(base, from, to);
    setTypeId(next);
    setValues(card ? kept : { ...defaults(to), ...kept });
    setDropped(card && next !== card.cardTypeId ? dropped : []);
    setTouched(true);
  };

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
      const out = await api.saveCard({ id: card?.id ?? null, cardTypeId: typeId, name, values: clean, parked: card ? parked : null, templateId: templateChoice, layout });
      if (then === "new") {
        setSaved(`Saved "${out.name}".`);
        navigate(`/cards/new?type=${typeId}&after=${out.id}`);
      } else if (isNew) {
        navigate(`/cards/${out.id}`, { replace: true });
      } else {
        setCard(out);
        setValues(out.values);
        setParked(out.parked ?? {});
        setTemplateChoice(out.templateId);
        setLayout(out.layout ?? {});
        setDropped([]);
        setTouched(false);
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

  async function trash() {
    setConfirmTrash(false);
    try {
      await api.trashCards([card!.id]);
      navigate("/cards");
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

  return (
    <>
      <PageHeader
        title={isNew ? "New card" : card?.name ?? "Card"}
        subtitle={<Link to="/cards">← Back to cards</Link>}
        actions={
          card && (
            <>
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
      <div className="editor-layout">
      <form className="panel stack card-form" onSubmit={(e) => void save(e, "stay")}>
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
        {dropped.length > 0 && (
          <Notice kind="info">
            {type?.name} has no field for: {dropped.join(", ")}. Those values are kept aside on this card when you save, and you can put them back
            later.
          </Notice>
        )}
        {type?.data.fields.length === 0 && <p className="muted">This card type has no fields besides the name.</p>}
        <div className="field-grid">
          {type?.data.fields.map((f) => (
            <div key={f.id} className={`field ${f.kind === "longText" || f.kind === "keywords" || f.kind === "requirements" ? "wide" : ""}`}>
              <span className="field-label">
                {f.label}
                {f.required && <span aria-hidden> *</span>}
              </span>
              <FieldInput field={f} value={values[f.id]} snap={snap} assets={assets} disabled={readOnly} onChange={(v) => (setValues({ ...values, [f.id]: v }), setTouched(true))} />
              {f.help && <small className="muted">{f.help}</small>}
              {problems[f.id] && touched && <small className="error">{problems[f.id]}</small>}
            </div>
          ))}
        </div>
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
      </form>
      <CardPreview
        snap={snap}
        draft={{ name, cardTypeId: typeId, values }}
        card={card}
        templateChoice={templateChoice}
        onTemplateChoice={(t) => (setTemplateChoice(t), setTouched(true))}
        layout={layout}
        onLayout={(l) => (setLayout(l), setTouched(true))}
        readOnly={readOnly}
        onUpdated={() => setReload((n) => n + 1)}
      />
      </div>
      {confirmTrash && (
        <ConfirmDialog
          title={`Move "${card?.name}" to the trash?`}
          confirmLabel="Move to trash"
          message={<p>You can restore it from the trash later.</p>}
          onConfirm={() => void trash()}
          onCancel={() => setConfirmTrash(false)}
        />
      )}
    </>
  );
}
