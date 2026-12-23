// Set planner: describe a set as slots, then watch them fill as cards are
// made and see what is still missing. A plan only counts cards; it never
// changes one.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Link, Navigate, useNavigate } from "react-router-dom";
import { api, errorMessage } from "../api/client";
import type { Card, SetupSnapshot } from "../api/types";
import { ConfirmDialog, Modal, Notice, PageHeader } from "../components/ui";
import { useApp } from "../state/AppContext";
import { studioApi, type BoardColumn, type CardNotes } from "../studio/api";
import { MAX_SLOTS, MAX_WANT, PLANS_KEY, fillPlan, gridSlots, newPlan, newSlot, planCards, readPlans, slotValues, type PlanSlot, type SetPlan } from "../studio/setPlan";
import { termFor } from "../table/terms";

/** Saves the plans shortly after a change, one save after the other. */
function useSavedPlans(projectId: string | undefined, onError: (m: string | null) => void) {
  const [plans, setPlans] = useState<SetPlan[] | null>(null);
  const pending = useRef<SetPlan[] | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const queue = useRef<Promise<unknown>>(Promise.resolve());
  const flush = useCallback(() => {
    if (timer.current) clearTimeout(timer.current);
    timer.current = null;
    const p = pending.current;
    if (!p) return;
    pending.current = null;
    queue.current = queue.current.then(() => studioApi.saveDocument(PLANS_KEY, p)).then(
      () => onError(null),
      (e) => onError(`The plan was not saved: ${errorMessage(e)}`),
    );
  }, [onError]);
  useEffect(() => {
    if (!projectId) return;
    let stale = false;
    studioApi.document(PLANS_KEY).then(
      (d) => !stale && setPlans(readPlans(d)),
      (e) => !stale && onError(errorMessage(e)),
    );
    return () => {
      stale = true;
      flush();
    };
  }, [projectId, flush, onError]);
  const change = (next: SetPlan[]) => {
    setPlans(next);
    pending.current = next;
    if (timer.current) clearTimeout(timer.current);
    timer.current = setTimeout(flush, 600);
  };
  return { plans, change, flush };
}

export function SetPlanner() {
  const { project } = useApp();
  const navigate = useNavigate();
  const [snap, setSnap] = useState<SetupSnapshot | null>(null);
  const [cards, setCards] = useState<Card[]>([]);
  const [notes, setNotes] = useState<Record<string, CardNotes>>({});
  const [columns, setColumns] = useState<BoardColumn[]>([]);
  const [error, setError] = useState<string | null>(null);
  const { plans, change, flush } = useSavedPlans(project?.summary.id, setError);
  const [planId, setPlanId] = useState("");
  const [onlyMissing, setOnlyMissing] = useState(false);
  const [openSlot, setOpenSlot] = useState<string | null>(null);
  const [modal, setModal] = useState<"new" | "grid" | "delete" | null>(null);

  useEffect(() => {
    if (!project) return;
    Promise.all([api.getSetup(), api.listCards({})]).then(
      ([s, c]) => {
        setSnap(s);
        setCards(c);
      },
      (e) => setError(errorMessage(e)),
    );
    studioApi.cardNotes().then((n) => setNotes(n ?? {}), () => undefined);
    studioApi.board().then((b) => setColumns(b ?? []), () => undefined);
  }, [project]);

  const plan = plans?.find((p) => p.id === planId) ?? plans?.[0];
  const counted = useMemo(() => (plan && snap ? planCards(plan, cards, snap, notes) : []), [plan, cards, snap, notes]);
  const fill = useMemo(() => (plan && snap ? fillPlan(plan, counted, snap) : null), [plan, counted, snap]);

  if (!project) return <Navigate to="/projects" replace />;
  if (!snap || !plans) return error ? <Notice kind="error">{error}</Notice> : <p className="muted">Loading…</p>;
  const readOnly = project.readOnly;
  const setWord = termFor(snap.rules.terms, "cardSet");
  const update = (patch: Partial<SetPlan>) => plan && change(plans.map((p) => (p.id === plan.id ? { ...p, ...patch } : p)));
  const updateSlot = (id: string, patch: Partial<PlanSlot>) => plan && update({ slots: plan.slots.map((s) => (s.id === id ? { ...s, ...patch } : s)) });
  const makeCard = (slot: PlanSlot) => {
    const type = snap.cardTypes.find((t) => t.id === slot.typeId) ?? snap.cardTypes[0];
    if (!type || !plan) return;
    flush();
    navigate(`/cards/new?type=${type.id}`, { state: { values: slotValues(slot, plan, type) } });
  };

  /** What is still missing, counted by one part of the slots. */
  const missingBy = (key: "rarityId" | "elementId" | "typeId", items: { id: string; name: string }[]) => {
    const n = new Map<string, number>();
    plan?.slots.forEach((s) => {
      const short = s.want - (fill?.slots[s.id]?.length ?? 0);
      if (short > 0 && s[key]) n.set(s[key], (n.get(s[key]) ?? 0) + short);
    });
    const text = [...items, { id: "-", name: "No element" }].filter((i) => n.has(i.id)).map((i) => `${n.get(i.id)} ${i.name}`);
    return text.length ? text.join(", ") : null;
  };
  const missing = [missingBy("typeId", snap.cardTypes), missingBy("elementId", snap.elements), missingBy("rarityId", snap.rarities)].filter(Boolean);
  const shown = plan?.slots.filter((s) => !onlyMissing || (fill?.slots[s.id]?.length ?? 0) < s.want) ?? [];

  return (
    <>
      <PageHeader
        title="Set planner"
        subtitle="Describe a set as slots and see which cards are still missing"
        actions={
          <button className="primary" disabled={readOnly} onClick={() => setModal("new")}>
            New plan
          </button>
        }
      />
      {error && <Notice kind="error">{error}</Notice>}
      {!plan || !fill ? (
        <section className="panel">
          <p className="muted">No plans yet. A plan says how many cards you want of each kind, such as "3 common Fire Units that cost 1 to 2". Your cards then fill it by themselves.</p>
        </section>
      ) : (
        <>
          <section className="panel stack">
            <div className="row wrap">
              {plans.length > 1 && (
                <label>
                  Plan
                  <select value={plan.id} onChange={(e) => (setPlanId(e.target.value), setOpenSlot(null))}>
                    {plans.map((p) => (
                      <option key={p.id} value={p.id}>
                        {p.name}
                      </option>
                    ))}
                  </select>
                </label>
              )}
              <label className="grow">
                Name
                <input value={plan.name} maxLength={80} disabled={readOnly} onChange={(e) => update({ name: e.target.value || " " })} onBlur={() => update({ name: plan.name.trim() || "Unnamed plan" })} />
              </label>
              {(snap.cardSets?.length ?? 0) > 0 && (
                <Pick label={`Cards of this ${setWord.toLowerCase()}`} value={plan.setId} items={snap.cardSets ?? []} any="Every card" disabled={readOnly} onChange={(setId) => update({ setId })} />
              )}
              <Pick label="Cards with this status" value={plan.status} items={columns} any="Any status" disabled={readOnly} onChange={(status) => update({ status })} />
              <button type="button" className="danger-text" disabled={readOnly} onClick={() => setModal("delete")}>
                Delete plan…
              </button>
            </div>
            <div className="plan-progress">
              <progress aria-label="Slots filled" max={Math.max(1, fill.want)} value={fill.have} />
              <strong>
                {fill.have} of {fill.want} {fill.want === 1 ? "card" : "cards"}
              </strong>
            </div>
            {fill.want > 0 && fill.have === fill.want ? (
              <p className="small">Every slot is full.</p>
            ) : (
              missing.length > 0 && (
                <p className="small" aria-label="Missing">
                  Still missing: {missing.join(" · ")}.
                </p>
              )
            )}
          </section>

          <section className="panel stack">
            <div className="row wrap">
              <button type="button" disabled={readOnly || plan.slots.length >= MAX_SLOTS} onClick={() => update({ slots: [...plan.slots, newSlot()] })}>
                Add a slot
              </button>
              <button type="button" disabled={readOnly || plan.slots.length >= MAX_SLOTS || !snap.rarities.length} onClick={() => setModal("grid")}>
                Add many slots…
              </button>
              <span className="spacer" />
              <label className="check">
                <input type="checkbox" checked={onlyMissing} onChange={(e) => setOnlyMissing(e.target.checked)} />
                Only slots with cards missing
              </label>
            </div>
            {plan.slots.length === 0 ? (
              <p className="muted">No slots yet. Add one, or add many at once for each element and rarity.</p>
            ) : shown.length === 0 ? (
              <p className="muted">No slot has cards missing.</p>
            ) : (
              <div className="scroll-x">
                <table className="table compact plan-slots" aria-label="Slots">
                  <thead>
                    <tr>
                      <th>Cards</th>
                      <th>Card type</th>
                      <th>Element</th>
                      <th>Rarity</th>
                      <th>Total cost</th>
                      <th>Note</th>
                      <th>Filled</th>
                      <th />
                    </tr>
                  </thead>
                  <tbody>
                    {shown.map((s) => {
                      const have = fill.slots[s.id] ?? [];
                      const n = plan.slots.indexOf(s) + 1;
                      const pick = (label: string, key: "typeId" | "elementId" | "rarityId", items: { id: string; name: string }[], none = false) => (
                        <td>
                          <select aria-label={`${label} of slot ${n}`} value={s[key]} disabled={readOnly} onChange={(e) => updateSlot(s.id, { [key]: e.target.value })}>
                            <option value="">Any</option>
                            {none && <option value="-">No element</option>}
                            {items.map((i) => (
                              <option key={i.id} value={i.id}>
                                {i.name}
                              </option>
                            ))}
                            {s[key] && s[key] !== "-" && !items.some((i) => i.id === s[key]) && <option value={s[key]}>(deleted)</option>}
                          </select>
                        </td>
                      );
                      const limit = (label: string, key: "costMin" | "costMax") => (
                        <input
                          type="number"
                          min={0}
                          max={999}
                          aria-label={`${label} cost of slot ${n}`}
                          placeholder={key === "costMin" ? "from" : "to"}
                          value={s[key] ?? ""}
                          disabled={readOnly}
                          onChange={(e) => updateSlot(s.id, { [key]: e.target.value === "" ? null : Math.max(0, Number(e.target.value)) })}
                        />
                      );
                      return (
                        <tr key={s.id} className={have.length >= s.want ? "slot-full" : ""}>
                          <td>
                            <input type="number" min={0} max={MAX_WANT} aria-label={`Cards in slot ${n}`} value={s.want} disabled={readOnly} onChange={(e) => updateSlot(s.id, { want: Math.min(MAX_WANT, Math.max(0, Math.round(Number(e.target.value) || 0))) })} />
                          </td>
                          {pick("Card type", "typeId", snap.cardTypes)}
                          {pick("Element", "elementId", snap.elements, true)}
                          {pick("Rarity", "rarityId", snap.rarities)}
                          <td>
                            <span className="cost-range">
                              {limit("Lowest", "costMin")}
                              {limit("Highest", "costMax")}
                            </span>
                          </td>
                          <td>
                            <input aria-label={`Note of slot ${n}`} value={s.note} maxLength={200} placeholder="Draws cards" disabled={readOnly} onChange={(e) => updateSlot(s.id, { note: e.target.value })} />
                          </td>
                          <td>
                            <button type="button" className={`link slot-count${have.length >= s.want ? " diff-more" : ""}`} aria-expanded={openSlot === s.id} aria-label={`${have.length} of ${s.want} cards in slot ${n}`} onClick={() => setOpenSlot(openSlot === s.id ? null : s.id)}>
                              {have.length} of {s.want}
                            </button>
                            {openSlot === s.id && (
                              <ul className="plain-list small" aria-label={`Cards filling slot ${n}`}>
                                {have.map((c) => (
                                  <li key={c.id}>
                                    <Link to={`/cards/${c.id}`}>{c.name}</Link>
                                  </li>
                                ))}
                                {have.length === 0 && <li className="muted">None yet</li>}
                              </ul>
                            )}
                          </td>
                          <td>
                            <span className="slot-actions">
                            <button type="button" disabled={readOnly || !snap.cardTypes.length} aria-label={`Make a card for slot ${n}`} onClick={() => makeCard(s)}>
                              Make a card
                            </button>
                            <button type="button" className="link small" disabled={readOnly || plan.slots.length >= MAX_SLOTS} aria-label={`Copy slot ${n}`} onClick={() => update({ slots: plan.slots.flatMap((x) => (x.id === s.id ? [x, { ...x, id: crypto.randomUUID() }] : [x])) })}>
                              Copy
                            </button>
                            <button type="button" className="link small" disabled={readOnly} aria-label={`Remove slot ${n}`} onClick={() => update({ slots: plan.slots.filter((x) => x.id !== s.id) })}>
                              Remove
                            </button>
                            </span>
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              </div>
            )}
            {fill.extra.length > 0 && (
              <details>
                <summary>
                  {fill.extra.length} {fill.extra.length === 1 ? "card has" : "cards have"} no slot
                </summary>
                <ul className="plain-list small plan-extra">
                  {fill.extra.slice(0, 200).map((c) => (
                    <li key={c.id}>
                      <Link to={`/cards/${c.id}`}>{c.name}</Link>
                    </li>
                  ))}
                  {fill.extra.length > 200 && <li className="muted">and {fill.extra.length - 200} more</li>}
                </ul>
              </details>
            )}
          </section>
        </>
      )}

      {modal === "new" && (
        <NewPlanDialog
          onClose={() => setModal(null)}
          onCreate={(name) => {
            const p = newPlan(name);
            change([...plans, p]);
            setPlanId(p.id);
            setModal(null);
          }}
        />
      )}
      {modal === "grid" && plan && (
        <GridDialog
          snap={snap}
          room={MAX_SLOTS - plan.slots.length}
          onClose={() => setModal(null)}
          onAdd={(slots) => {
            update({ slots: [...plan.slots, ...slots] });
            setModal(null);
          }}
        />
      )}
      {modal === "delete" && plan && (
        <ConfirmDialog
          title={`Delete the plan "${plan.name}"?`}
          message={<p>Its slots go. No card changes.</p>}
          confirmLabel="Delete plan"
          danger
          onCancel={() => setModal(null)}
          onConfirm={() => {
            change(plans.filter((p) => p.id !== plan.id));
            setPlanId("");
            setModal(null);
          }}
        />
      )}
    </>
  );
}

function Pick({ label, value, items, any, disabled, onChange }: { label: string; value: string; items: { id: string; name: string }[]; any: string; disabled: boolean; onChange: (v: string) => void }) {
  return (
    <label>
      {label}
      <select value={value} disabled={disabled} onChange={(e) => onChange(e.target.value)}>
        <option value="">{any}</option>
        {items.map((i) => (
          <option key={i.id} value={i.id}>
            {i.name}
          </option>
        ))}
        {value && !items.some((i) => i.id === value) && <option value={value}>(deleted)</option>}
      </select>
    </label>
  );
}

function NewPlanDialog({ onClose, onCreate }: { onClose: () => void; onCreate: (name: string) => void }) {
  const [name, setName] = useState("");
  return (
    <Modal title="New plan" onClose={onClose}>
      <form
        className="stack"
        onSubmit={(e) => {
          e.preventDefault();
          if (name.trim()) onCreate(name.trim());
        }}
      >
        <label>
          Name
          <input value={name} maxLength={80} placeholder="First set" onChange={(e) => setName(e.target.value)} />
        </label>
        <div className="modal-actions">
          <button type="button" onClick={onClose}>
            Cancel
          </button>
          <button type="submit" className="primary" disabled={!name.trim()}>
            Create plan
          </button>
        </div>
      </form>
    </Modal>
  );
}

/** Slots for each element and rarity at once. */
function GridDialog({ snap, room, onClose, onAdd }: { snap: SetupSnapshot; room: number; onClose: () => void; onAdd: (s: PlanSlot[]) => void }) {
  const [typeId, setTypeId] = useState("");
  const [elements, setElements] = useState<string[]>(snap.elements.map((e) => e.id));
  const [want, setWant] = useState<Record<string, number>>({});
  const slots = gridSlots(typeId, elements, snap.rarities.map((r) => ({ id: r.id, want: want[r.id] ?? 0 })));
  const total = slots.reduce((n, s) => n + s.want, 0);
  return (
    <Modal title="Add many slots" onClose={onClose}>
      <form
        className="stack"
        onSubmit={(e) => {
          e.preventDefault();
          if (slots.length && slots.length <= room) onAdd(slots);
        }}
      >
        <Pick label="Card type" value={typeId} items={snap.cardTypes} any="Any" disabled={false} onChange={setTypeId} />
        <fieldset>
          <legend>For each of these elements</legend>
          <div className="row wrap">
            {snap.elements.map((e) => (
              <label key={e.id} className="check">
                <input type="checkbox" checked={elements.includes(e.id)} onChange={() => setElements(elements.includes(e.id) ? elements.filter((x) => x !== e.id) : [...elements, e.id])} />
                {e.name}
              </label>
            ))}
          </div>
          {elements.length === 0 && <p className="muted small">None picked: one set of slots for any element.</p>}
        </fieldset>
        <fieldset>
          <legend>Cards of each rarity</legend>
          <div className="row wrap">
            {snap.rarities.map((r) => (
              <label key={r.id}>
                {r.name}
                <input type="number" className="narrow" min={0} max={MAX_WANT} value={want[r.id] ?? 0} onChange={(e) => setWant({ ...want, [r.id]: Math.min(MAX_WANT, Math.max(0, Math.round(Number(e.target.value) || 0))) })} />
              </label>
            ))}
          </div>
        </fieldset>
        {slots.length > room ? <Notice kind="warning">A plan can have at most {MAX_SLOTS} slots; there is room for {room} more.</Notice> : <p className="muted small">{slots.length ? `Adds ${slots.length} slots for ${total} cards.` : "Say how many cards you want of a rarity."}</p>}
        <div className="modal-actions">
          <button type="button" onClick={onClose}>
            Cancel
          </button>
          <button type="submit" className="primary" disabled={!slots.length || slots.length > room}>
            Add slots
          </button>
        </div>
      </form>
    </Modal>
  );
}
