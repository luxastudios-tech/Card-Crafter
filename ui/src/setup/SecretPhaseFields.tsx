// A turn phase in which everyone places cards face down at the same time.
import type { Phase, SecretPhase, SetupSnapshot } from "../api/types";
import { numberFieldOptions } from "../effects/controls";

export function SecretPhaseFields({ phase, snap, disabled, onChange }: { phase: Phase; snap: SetupSnapshot; disabled?: boolean; onChange: (p: Phase) => void }) {
  const secret = phase.secret;
  const set = (patch: Partial<SecretPhase>) => {
    const next = { cards: 1, ...secret, ...patch };
    if (!next.order) {
      delete next.order;
      delete next.lowest;
    }
    if (!next.lowest) delete next.lowest;
    onChange({ ...phase, secret: next });
  };
  const fields = numberFieldOptions(snap);
  return (
    <>
      <label className="check" title="Everyone places cards from their hand face down at the same time. Then all cards are shown and played one after another.">
        <input
          type="checkbox"
          aria-label={`${phase.name}: everyone places cards in secret`}
          checked={!!secret}
          disabled={disabled}
          onChange={(e) => {
            const { secret: _, ...rest } = phase;
            onChange(e.target.checked ? { ...rest, secret: { cards: 1 } } : rest);
          }}
        />
        Everyone places cards in secret
      </label>
      {secret && (
        <>
          <label>
            Cards each player places
            <select aria-label={`${phase.name}: cards placed`} value={secret.cards ?? 1} disabled={disabled} onChange={(e) => set({ cards: Number(e.target.value) })}>
              {[1, 2, 3, 4, 5].map((n) => (
                <option key={n} value={n}>
                  Up to {n}
                </option>
              ))}
              {(secret.cards ?? 1) > 5 && <option value={secret.cards}>Up to {secret.cards}</option>}
              <option value={0}>As many as they can pay for</option>
            </select>
          </label>
          <label>
            Played in the order of
            <select aria-label={`${phase.name}: order`} value={secret.order ?? ""} disabled={disabled} onChange={(e) => set({ order: e.target.value || undefined })}>
              <option value="">Turns, starting with whose turn it is</option>
              {fields.map((f) => (
                <option key={f.value} value={f.value}>
                  {f.label}
                </option>
              ))}
              {secret.order && !fields.some((f) => f.value === secret.order) && <option value={secret.order}>{secret.order} (no longer a card number)</option>}
            </select>
          </label>
          {secret.order && (
            <label>
              Goes first
              <select aria-label={`${phase.name}: goes first`} value={secret.lowest ? "lowest" : "highest"} disabled={disabled} onChange={(e) => set({ lowest: e.target.value === "lowest" || undefined })}>
                <option value="highest">The highest number</option>
                <option value="lowest">The lowest number</option>
              </select>
            </label>
          )}
        </>
      )}
    </>
  );
}
