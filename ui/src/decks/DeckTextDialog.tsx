// The open deck as plain text: copy it to share, or paste a list to build
// the deck from it.
import { useMemo, useState } from "react";
import type { Card, DeckEntry, SetupSnapshot } from "../api/types";
import { Modal, Notice } from "../components/ui";
import { deckToText, readDeckText } from "./deckText";

export function DeckTextDialog({
  deck,
  cards,
  snap,
  leaderLabel,
  onClose,
  onUse,
}: {
  deck: { cards: DeckEntry[]; leaderId: string | null };
  cards: Card[];
  snap: SetupSnapshot;
  /** Set when the game has leaders. */
  leaderLabel: string | null;
  onClose: () => void;
  onUse: (cards: DeckEntry[], leaderId: string | null, message: string) => void;
}) {
  const byId = useMemo(() => new Map(cards.map((c) => [c.id, c])), [cards]);
  const own = useMemo(() => deckToText(deck, byId, snap, leaderLabel ?? "Leader"), [deck, byId, snap, leaderLabel]);
  const [text, setText] = useState(own);
  const [copied, setCopied] = useState<string | null>(null);
  const changed = text !== own;
  const read = useMemo(() => (changed ? readDeckText(text, cards, leaderLabel ?? "Leader") : null), [changed, text, cards, leaderLabel]);
  const n = read?.cards.reduce((a, e) => a + e.count, 0) ?? 0;
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(text);
      setCopied("Copied.");
    } catch {
      setCopied("Select the text and press Ctrl+C to copy it.");
    }
  };
  const use = (add: boolean) => {
    if (!read) return;
    const next = add ? deck.cards.map((e) => ({ ...e })) : [];
    for (const e of read.cards) {
      const have = next.find((x) => x.cardId === e.cardId);
      if (have) have.count = Math.min(99, have.count + e.count);
      else next.push({ ...e });
    }
    const leaderId = leaderLabel && read.leaderId ? read.leaderId : deck.leaderId;
    onUse(next, leaderId, `${add ? "Added" : "Put"} ${n} ${n === 1 ? "card" : "cards"} ${add ? "to" : "in"} the deck.${read.unknown.length ? ` Not in this game: ${read.unknown.join(", ")}.` : ""} Save the deck to keep it.`);
  };
  return (
    <Modal title="Deck as text" onClose={onClose}>
      <div className="stack">
        <p className="muted small">Copy this list to share the deck, or paste another list over it. One card per line, such as “3 Ember Scout” or “Ember Scout x3”.</p>
        <label>
          Deck list
          <textarea rows={14} className="mono" value={text} spellCheck={false} onChange={(e) => (setText(e.target.value), setCopied(null))} />
        </label>
        <div className="row">
          <button type="button" onClick={() => void copy()} disabled={!text}>
            Copy
          </button>
          {changed && (
            <button type="button" onClick={() => setText(own)}>
              Back to this deck
            </button>
          )}
          {copied && (
            <span role="status" className="muted small">
              {copied}
            </span>
          )}
        </div>
        {read && (
          <p role="status">
            <strong>
              {n} {n === 1 ? "card" : "cards"}
            </strong>{" "}
            found{leaderLabel && read.leaderId ? `, ${leaderLabel}: ${byId.get(read.leaderId)?.name}` : ""}.
          </p>
        )}
        {read && read.unknown.length > 0 && <Notice kind="warning">Not in this game, left out: {read.unknown.join(", ")}.</Notice>}
        {read && read.unsure.length > 0 && <Notice kind="info">Several cards are called {read.unsure.join(", ")}. The first one is used.</Notice>}
        <div className="modal-actions">
          <button type="button" onClick={onClose}>
            {changed ? "Cancel" : "Close"}
          </button>
          {read && n > 0 && deck.cards.length > 0 && (
            <button type="button" onClick={() => use(true)}>
              Add to the deck
            </button>
          )}
          {read && (
            <button type="button" className="primary" disabled={n === 0} onClick={() => use(false)}>
              {deck.cards.length > 0 ? "Replace the deck’s cards" : "Use this list"}
            </button>
          )}
        </div>
      </div>
    </Modal>
  );
}
