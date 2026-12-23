// Pick cards to put in one zone of a scenario. It stays open so several can
// be added; each click adds one copy.
import { useMemo, useState } from "react";
import type { Card, SetupSnapshot } from "../api/types";
import { Modal } from "../components/ui";
import { CardFace } from "../render/CardFace";

const SHOWN = 60;

export function CardPicker({ title, cards, snap, count, onAdd, onClose }: { title: string; cards: Card[]; snap: SetupSnapshot; count: number; onAdd: (card: Card) => void; onClose: () => void }) {
  const [text, setText] = useState("");
  const [type, setType] = useState("");
  const [added, setAdded] = useState<string | null>(null);
  const found = useMemo(() => {
    const words = text.trim().toLowerCase().split(/\s+/).filter(Boolean);
    return cards.filter((c) => (!type || c.cardTypeId === type) && words.every((w) => c.name.toLowerCase().includes(w)));
  }, [cards, text, type]);
  return (
    <Modal title={title} onClose={onClose}>
      <div className="row wrap">
        <label className="grow">
          Find a card
          <input aria-label="Find a card" value={text} placeholder="Name" onChange={(e) => setText(e.target.value)} />
        </label>
        <label>
          Card type
          <select aria-label="Card type" value={type} onChange={(e) => setType(e.target.value)}>
            <option value="">Any</option>
            {snap.cardTypes.map((t) => (
              <option key={t.id} value={t.id}>
                {t.name}
              </option>
            ))}
          </select>
        </label>
      </div>
      <ul className="scenario-picker" aria-label="Cards to add">
        {found.slice(0, SHOWN).map((c) => (
          <li key={c.id}>
            <button
              type="button"
              className="scenario-card"
              aria-label={`Add ${c.name}`}
              onClick={() => {
                onAdd(c);
                setAdded(c.name);
              }}
            >
              <CardFace card={c} snap={snap} fallback={<span className="bench-card-text">{c.name}</span>} />
              <span className="small">{c.name}</span>
            </button>
          </li>
        ))}
      </ul>
      {found.length === 0 && <p className="muted">No card matches.</p>}
      {found.length > SHOWN && <p className="muted small">Showing {SHOWN} of {found.length}. Type a name to find the others.</p>}
      <div className="modal-actions">
        <span className="muted small grow" role="status">
          {added ? `Added ${added}. ` : ""}
          {count} {count === 1 ? "card" : "cards"} here now.
        </span>
        <button className="primary" onClick={onClose}>
          Done
        </button>
      </div>
    </Modal>
  );
}
