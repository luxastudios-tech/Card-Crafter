// Card packs > Sealed and draft: the creator's settings for limited events.
// Saved with the other pack settings (`rules.packs.limited`).
import { useMemo, useState } from "react";
import type { Card, CardPack, LimitedRules, SetupSnapshot } from "../api/types";
import { Section } from "../components/ui";
import { Check, NumberInput } from "../setup/controls";

/** Drop parts left at their defaults so untouched rules save as before. */
export function tidyLimited(l: LimitedRules | undefined): LimitedRules | undefined {
  if (!l) return undefined;
  const out: LimitedRules = {};
  const s = l.sealed;
  if (s && (s.enabled || s.packs?.length)) out.sealed = { enabled: s.enabled, ...(s.packs?.length ? { packs: s.packs } : {}) };
  const d = l.draft;
  if (d && (d.enabled || (d.seats ?? 8) !== 8 || d.rounds?.length)) out.draft = { enabled: d.enabled, seats: d.seats ?? 8, ...(d.rounds?.length ? { rounds: d.rounds } : {}) };
  const k = l.deck;
  if (k) {
    const deck: NonNullable<LimitedRules["deck"]> = {};
    if (k.minCards !== undefined && k.minCards !== null) deck.minCards = k.minCards;
    if (k.maxCards !== undefined && k.maxCards !== null) deck.maxCards = k.maxCards;
    if (k.freeCards?.length) deck.freeCards = k.freeCards;
    if (k.keepCopyLimits) deck.keepCopyLimits = true;
    if (Object.keys(deck).length) out.deck = deck;
  }
  return Object.keys(out).length ? out : undefined;
}

/** Forget a deleted pack everywhere sealed and draft use it. */
export function withoutPack(l: LimitedRules | undefined, packId: string): LimitedRules | undefined {
  if (!l) return l;
  const sealed = l.sealed && { ...l.sealed, packs: (l.sealed.packs ?? []).filter((p) => p.packId !== packId) };
  const draft = l.draft && { ...l.draft, rounds: (l.draft.rounds ?? []).filter((r) => r !== packId) };
  return {
    ...l,
    ...(sealed ? { sealed: { ...sealed, enabled: sealed.enabled && sealed.packs.length > 0 } } : {}),
    ...(draft ? { draft: { ...draft, enabled: draft.enabled && draft.rounds.length > 0 } } : {}),
  };
}

const MAX_SEALED = 30;
const MAX_ROUNDS = 6;

export function LimitedSettings({
  value,
  onChange,
  packs,
  cards,
  snap,
  disabled,
}: {
  value: LimitedRules;
  onChange: (l: LimitedRules) => void;
  packs: CardPack[];
  cards: Card[];
  snap: SetupSnapshot;
  disabled?: boolean;
}) {
  const sealed = value.sealed ?? { enabled: false, packs: [] };
  const draft = value.draft ?? { enabled: false, seats: 8, rounds: [] };
  const deck = value.deck ?? {};
  const sealedPacks = sealed.packs ?? [];
  const rounds = draft.rounds ?? [];
  const sealedTotal = sealedPacks.reduce((n, p) => n + p.count, 0);
  const firstPack = packs[0]?.id;
  const [search, setSearch] = useState("");
  const free = useMemo(() => new Set(deck.freeCards ?? []), [deck.freeCards]);
  const shown = useMemo(() => {
    const q = search.trim().toLowerCase();
    return cards.filter((c) => free.has(c.id) || (q && c.name.toLowerCase().includes(q))).slice(0, 60);
  }, [cards, free, search]);
  const packSelect = (label: string, id: string, onPick: (id: string) => void) => (
    <select aria-label={label} value={id} disabled={disabled} onChange={(e) => onPick(e.target.value)}>
      {!packs.some((p) => p.id === id) && <option value={id}>Missing pack</option>}
      {packs.map((p) => (
        <option key={p.id} value={p.id}>
          {p.name}
        </option>
      ))}
    </select>
  );
  const set = (patch: Partial<LimitedRules>) => onChange({ ...value, ...patch });
  const gameMin = snap.rules.deck.minSize;

  return (
    <Section title="Sealed and draft">
      <p className="small muted">
        Events where a player builds a deck only from packs opened for it, then plays computer rivals who did the same. They work whether or not packs unlock cards, and the cards of an event never join the player's collection. In the published game they sit under Sealed &amp; draft, next to Play and Decks.
        {packs.length === 0 && " Make a pack first."}
      </p>

      <div className="stack tight" role="group" aria-label="Sealed">
        <Check
          label="Sealed: open packs and build a deck from them"
          checked={sealed.enabled}
          disabled={disabled || packs.length === 0}
          onChange={(on) => set({ sealed: { enabled: on, packs: on && sealedPacks.length === 0 && firstPack ? [{ packId: firstPack, count: 6 }] : sealedPacks } })}
        />
        {sealed.enabled && (
          <>
            <ul className="pack-card-list" aria-label="Sealed packs">
              {sealedPacks.map((pc, i) => (
                <li key={i} className="row">
                  <NumberInput
                    label="Packs"
                    value={pc.count}
                    min={1}
                    max={MAX_SEALED}
                    disabled={disabled}
                    onChange={(v) => set({ sealed: { ...sealed, packs: sealedPacks.map((x, j) => (j === i ? { ...x, count: Math.max(1, Math.min(MAX_SEALED, v ?? 1)) } : x)) } })}
                  />
                  {packSelect(`Sealed pack ${i + 1}`, pc.packId, (id) => set({ sealed: { ...sealed, packs: sealedPacks.map((x, j) => (j === i ? { ...x, packId: id } : x)) } }))}
                  <button type="button" disabled={disabled} aria-label={`Remove sealed pack ${i + 1}`} onClick={() => set({ sealed: { ...sealed, packs: sealedPacks.filter((_, j) => j !== i) } })}>
                    Remove
                  </button>
                </li>
              ))}
            </ul>
            <div className="row">
              <button type="button" disabled={disabled || !firstPack} onClick={() => set({ sealed: { ...sealed, packs: [...sealedPacks, { packId: firstPack!, count: 1 }] } })}>
                Add a kind of pack
              </button>
              <span className={`small ${sealedTotal > MAX_SEALED ? "danger-text" : "muted"}`}>
                {sealedTotal} pack{sealedTotal === 1 ? "" : "s"} in all (at most {MAX_SEALED}). Three computer rivals open the same packs.
              </span>
            </div>
          </>
        )}
      </div>

      <div className="stack tight" role="group" aria-label="Draft">
        <Check
          label="Draft: pick a card, pass the pack, against computer drafters"
          checked={draft.enabled}
          disabled={disabled || packs.length === 0}
          onChange={(on) => set({ draft: { ...draft, enabled: on, rounds: on && rounds.length === 0 && firstPack ? [firstPack, firstPack, firstPack] : rounds } })}
        />
        {draft.enabled && (
          <>
            <NumberInput label="Drafters at the table (with the player)" value={draft.seats} min={2} max={8} disabled={disabled} onChange={(v) => set({ draft: { ...draft, seats: Math.max(2, Math.min(8, v ?? 8)) } })} />
            <ol className="pack-card-list" aria-label="Draft rounds">
              {rounds.map((r, i) => (
                <li key={i} className="row">
                  <span>Round {i + 1}</span>
                  {packSelect(`Round ${i + 1} pack`, r, (id) => set({ draft: { ...draft, rounds: rounds.map((x, j) => (j === i ? id : x)) } }))}
                  <span className="small muted">{i % 2 === 0 ? "passed left" : "passed right"}</span>
                  <button type="button" disabled={disabled || rounds.length <= 1} aria-label={`Remove round ${i + 1}`} onClick={() => set({ draft: { ...draft, rounds: rounds.filter((_, j) => j !== i) } })}>
                    Remove
                  </button>
                </li>
              ))}
            </ol>
            <div className="row">
              <button type="button" disabled={disabled || !firstPack || rounds.length >= MAX_ROUNDS} onClick={() => set({ draft: { ...draft, rounds: [...rounds, rounds[rounds.length - 1] ?? firstPack!] } })}>
                Add a round
              </button>
              <span className="small muted">Each drafter opens the round's pack, takes one card and passes the rest, until the packs are empty.</span>
            </div>
          </>
        )}
      </div>

      {(sealed.enabled || draft.enabled) && (
        <div className="stack tight" role="group" aria-label="Sealed and draft decks">
          <h3>Decks</h3>
          <div className="row wrap">
            <NumberInput label="Fewest cards" value={deck.minCards ?? null} allowEmpty min={0} max={500} disabled={disabled} onChange={(v) => set({ deck: { ...deck, minCards: v ?? undefined } })} />
            <NumberInput label="Most cards" value={deck.maxCards ?? null} allowEmpty min={1} max={500} disabled={disabled} onChange={(v) => set({ deck: { ...deck, maxCards: v ?? undefined } })} />
          </div>
          <p className="small muted">Empty: the game's deck size ({gameMin} or more). Players can use every copy they opened or picked; the game's other deck rules (elements, leader, custom rules) still apply.</p>
          <Check label="Also keep the game's copy limits" checked={!!deck.keepCopyLimits} disabled={disabled} onChange={(on) => set({ deck: { ...deck, keepCopyLimits: on || undefined } })} />
          <h3>Free cards</h3>
          <p className="small muted">Cards any event deck may add as many of as it likes without opening them, such as basic lands.</p>
          <input type="search" aria-label="Find free cards" placeholder="Search cards to add" value={search} disabled={disabled} onChange={(e) => setSearch(e.target.value)} />
          <ul className="pack-card-list" aria-label="Free cards">
            {shown.length === 0 && <li className="muted small">No free cards. Search to add some.</li>}
            {shown.map((c) => (
              <li key={c.id}>
                <label className="check">
                  <input
                    type="checkbox"
                    aria-label={`${c.name} is free`}
                    checked={free.has(c.id)}
                    disabled={disabled}
                    onChange={(e) => {
                      const next = new Set(free);
                      if (e.target.checked) next.add(c.id);
                      else next.delete(c.id);
                      set({ deck: { ...deck, freeCards: cards.filter((x) => next.has(x.id)).map((x) => x.id) } });
                    }}
                  />
                  {c.name}
                </label>
              </li>
            ))}
          </ul>
        </div>
      )}
    </Section>
  );
}
