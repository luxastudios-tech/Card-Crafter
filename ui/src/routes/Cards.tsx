// Card list: browse, search and filter the project's cards. Creating and
// editing cards comes with the Card Management phase.
import { useEffect, useState } from "react";
import { Link, Navigate } from "react-router-dom";
import { api, errorMessage } from "../api/client";
import type { Card, CardTypeData, SetupItem, SetupSnapshot } from "../api/types";
import { Modal, Notice, PageHeader } from "../components/ui";
import { formatFieldValue, nameOf } from "../setup/format";
import { useApp } from "../state/AppContext";

function fieldValue(card: Card, kind: string, type: SetupItem<CardTypeData> | undefined, snap: SetupSnapshot): string {
  const f = type?.data.fields.find((x) => x.kind === kind);
  return f ? formatFieldValue(f, card.values[f.id], snap) : "";
}

export function Cards() {
  const { project } = useApp();
  const [snap, setSnap] = useState<SetupSnapshot | null>(null);
  const [cards, setCards] = useState<Card[]>([]);
  const [search, setSearch] = useState("");
  const [typeId, setTypeId] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [open, setOpen] = useState<Card | null>(null);

  useEffect(() => {
    if (!project) return;
    api.getSetup().then(setSnap, (e) => setError(errorMessage(e)));
  }, [project]);

  useEffect(() => {
    if (!project) return;
    let stale = false;
    api
      .listCards({ search: search || undefined, cardTypeId: typeId || undefined })
      .then((c) => !stale && setCards(c), (e) => setError(errorMessage(e)));
    return () => {
      stale = true;
    };
  }, [project, search, typeId]);

  if (!project) return <Navigate to="/projects" replace />;
  const typeOf = (c: Card) => snap?.cardTypes.find((t) => t.id === c.cardTypeId);

  return (
    <>
      <PageHeader title="Cards" subtitle="Browse the cards in this project. Creating and editing cards arrives in the Card Management phase." />
      {error && <Notice kind="error">{error}</Notice>}
      <div className="row wrap">
        <label className="grow">
          Search
          <input type="search" value={search} onChange={(e) => setSearch(e.target.value)} placeholder="Card name" />
        </label>
        <label>
          Card type
          <select value={typeId} onChange={(e) => setTypeId(e.target.value)}>
            <option value="">All types</option>
            {snap?.cardTypes.map((t) => (
              <option key={t.id} value={t.id}>
                {t.name}
              </option>
            ))}
          </select>
        </label>
      </div>
      <section className="panel">
        {snap && snap.cardCount === 0 ? (
          <p className="muted">
            This project has no cards yet. You can add the demo cards from <Link to="/setup">Game setup</Link>.
          </p>
        ) : cards.length === 0 ? (
          <p className="muted">No cards match.</p>
        ) : (
          <table className="table clickable" aria-label="Cards">
            <thead>
              <tr>
                <th>Name</th>
                <th>Type</th>
                <th>Element</th>
                <th>Cost</th>
                <th>Rarity</th>
              </tr>
            </thead>
            <tbody>
              {snap &&
                cards.map((c) => {
                  const t = typeOf(c);
                  return (
                    <tr key={c.id} onClick={() => setOpen(c)} tabIndex={0} onKeyDown={(e) => e.key === "Enter" && setOpen(c)}>
                      <td>
                        <strong>{c.name}</strong>
                        {c.isDemo && <span className="badge">Demo</span>}
                      </td>
                      <td>
                        <span className="swatch" style={{ background: t?.data.color ?? "transparent" }} aria-hidden />
                        {nameOf(snap.cardTypes, c.cardTypeId)}
                      </td>
                      <td>{fieldValue(c, "element", t, snap)}</td>
                      <td>{fieldValue(c, "cost", t, snap)}</td>
                      <td>{fieldValue(c, "rarity", t, snap)}</td>
                    </tr>
                  );
                })}
            </tbody>
          </table>
        )}
        <p className="muted small">
          {cards.length} of {snap?.cardCount ?? 0} cards
        </p>
      </section>
      {open && snap && (
        <Modal title={open.name} onClose={() => setOpen(null)}>
          <dl className="facts">
            <dt>Card type</dt>
            <dd>{nameOf(snap.cardTypes, open.cardTypeId)}</dd>
            {typeOf(open)?.data.fields.map((f) => (
              <FragmentRow key={f.id} label={f.label} value={formatFieldValue(f, open.values[f.id], snap)} />
            ))}
          </dl>
          <p className="muted small">Card artwork and layout come with the template designer.</p>
          <div className="modal-actions">
            <button onClick={() => setOpen(null)}>Close</button>
          </div>
        </Modal>
      )}
    </>
  );
}

function FragmentRow({ label, value }: { label: string; value: string }) {
  return (
    <>
      <dt>{label}</dt>
      <dd>{value || <span className="muted">—</span>}</dd>
    </>
  );
}
