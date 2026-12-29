// The studio's list of rewards, for anything that gives some: achievements,
// quests, prizes.
import { useEffect, useState, type ReactNode } from "react";
import { api } from "../api/client";
import type { Card, Deck, SetupSnapshot } from "../api/types";
import { NumberInput } from "../setup/controls";
import { MAX_REWARDS, currencies, lookKind, rewardProblem } from "./goals";
import type { Reward } from "./goalTypes";

const LABELS: Record<Reward["type"], string> = { currency: "Currency", points: "Pack points", packs: "Packs", card: "A card", title: "A title", look: "A look", deck: "A deck", unlockPack: "An Unlock Pack" };
const whole = (v: number | null, max: number) => Math.max(1, Math.min(max, Math.round(v ?? 1)));

export function CardSelect({ label, value, cards, onChange, disabled }: { label: string; value: string; cards: Card[]; onChange: (id: string) => void; disabled?: boolean }) {
  return (
    <label>
      {label}
      <select value={value} disabled={disabled} onChange={(e) => onChange(e.target.value)}>
        <option value="">Choose a card…</option>
        {value && !cards.some((c) => c.id === value) && <option value={value}>A missing card</option>}
        {cards.map((c) => (
          <option key={c.id} value={c.id}>
            {c.name}
          </option>
        ))}
      </select>
    </label>
  );
}

/** The game's decks; none until they are read. */
function useDecks(): Deck[] | null {
  const [decks, setDecks] = useState<Deck[] | null>(null);
  useEffect(() => {
    let there = true;
    void Promise.resolve()
      .then(() => api.listDecks())
      .catch(() => [])
      .then((d) => there && setDecks(d ?? []));
    return () => {
      there = false;
    };
  }, []);
  return decks;
}
const giveDeck = (d: Deck): Reward => {
  const cover = d.leaderId || d.cards[0]?.cardId;
  return { type: "deck", deckId: d.id, name: d.name, ...(cover ? { coverCardId: cover } : {}) };
};

export function RewardsEditor({ value, snap, cards, onChange, disabled, extra, quiet, single, campaign, addLabel = "Add a reward", max = MAX_REWARDS, label = "Rewards", noUnlockPacks }: { max?: number; /** For screen readers. */ label?: string; /** Inside an Unlock Pack, which cannot hold another. */ noUnlockPacks?: boolean; /** Inside a campaign. */ campaign?: boolean; /** Exactly one: nothing can be added. */ single?: boolean; addLabel?: string; /** More about one reward, on its row. */ extra?: (i: number, r: Reward) => ReactNode; /** Rewards that work here although they would not elsewhere. */ quiet?: (r: Reward) => boolean; value: Reward[] | undefined; snap: SetupSnapshot; cards: Card[]; onChange: (r: Reward[]) => void; disabled?: boolean }) {
  const list = value ?? [];
  const rules = snap.rules;
  const money = currencies(rules);
  // A pack kept for campaigns can be given only there.
  const packs = (rules.packs?.packs ?? []).filter((p) => campaign || !p.campaignOnly);
  const looks = rules.progression?.looks ?? [];
  const unlocks = rules.live?.unlockPacks ?? [];
  const decks = useDecks();
  const make: Record<Reward["type"], (() => Reward) | null> = {
    currency: money.length ? () => ({ type: "currency", ...(money[0].id ? { currency: money[0].id } : {}), amount: 50 }) : null,
    points: rules.packs?.enabled && rules.packs.earning?.enabled ? () => ({ type: "points", amount: 1 }) : null,
    packs: packs.length ? () => ({ type: "packs", packId: packs[0].id, count: 1 }) : null,
    card: cards.length ? () => ({ type: "card", cardId: cards[0].id, count: 1 }) : null,
    title: () => ({ type: "title", title: "Champion" }),
    look: looks.length ? () => ({ type: "look", lookId: looks[0].id }) : null,
    deck: decks?.length ? () => giveDeck(decks[0]) : null,
    unlockPack: unlocks.length ? () => ({ type: "unlockPack", packId: unlocks[0].id, count: 1 }) : null,
  };
  const kinds = (Object.keys(LABELS) as Reward["type"][]).filter((t) => t !== "unlockPack" || !noUnlockPacks);
  const edit = (i: number, r: Reward) => onChange(list.map((x, j) => (j === i ? r : x)));
  return (
    <div className="stack tight" role="group" aria-label={label}>
      {list.map((r, i) => {
        const problem = quiet?.(r) ? null : rewardProblem(rules, r);
        return (
          <div key={i} className="stack tight">
            <div className="row wrap reward-row" role="group" aria-label={`Reward ${i + 1}: ${LABELS[r.type]}`}>
              {r.type === "currency" && (
                <>
                  <NumberInput label="Amount" value={r.amount} min={1} max={1000000} disabled={disabled} onChange={(v) => edit(i, { ...r, amount: whole(v, 1000000) })} />
                  <label>
                    Currency
                    <select
                      value={r.currency ?? ""}
                      disabled={disabled}
                      onChange={(e) => edit(i, { type: "currency", amount: r.amount, ...(e.target.value ? { currency: e.target.value } : {}) })}
                    >
                      {!money.some((m) => m.id === (r.currency ?? "")) && <option value={r.currency ?? ""}>{r.currency ? "A missing currency" : "The shop's currency"}</option>}
                      {money.map((m) => (
                        <option key={m.id} value={m.id}>
                          {m.name}
                        </option>
                      ))}
                    </select>
                  </label>
                </>
              )}
              {r.type === "points" && <NumberInput label="Pack points" value={r.amount} min={1} max={1000000} disabled={disabled} onChange={(v) => edit(i, { ...r, amount: whole(v, 1000000) })} />}
              {r.type === "packs" && (
                <>
                  <NumberInput label="Packs" value={r.count} min={1} max={100} disabled={disabled} onChange={(v) => edit(i, { ...r, count: whole(v, 100) })} />
                  <label>
                    Pack
                    <select value={r.packId} disabled={disabled} onChange={(e) => edit(i, { ...r, packId: e.target.value })}>
                      {!packs.some((p) => p.id === r.packId) && <option value={r.packId}>A missing pack</option>}
                      {packs.map((p) => (
                        <option key={p.id} value={p.id}>
                          {p.name}
                        </option>
                      ))}
                    </select>
                  </label>
                </>
              )}
              {r.type === "card" && (
                <>
                  <NumberInput label="Copies" value={r.count} min={1} max={99} disabled={disabled} onChange={(v) => edit(i, { ...r, count: whole(v, 99) })} />
                  <CardSelect label="Card" value={r.cardId} cards={cards} disabled={disabled} onChange={(cardId) => edit(i, { ...r, cardId })} />
                </>
              )}
              {r.type === "title" && (
                <label>
                  Title
                  <input value={r.title} maxLength={60} disabled={disabled} onChange={(e) => edit(i, { ...r, title: e.target.value })} />
                </label>
              )}
              {r.type === "look" && (
                <label>
                  Look
                  <select value={r.lookId} disabled={disabled} onChange={(e) => edit(i, { ...r, lookId: e.target.value })}>
                    {!looks.some((l) => l.id === r.lookId) && <option value={r.lookId}>A missing look</option>}
                    {looks.map((l) => (
                      <option key={l.id} value={l.id}>
                        {l.name} ({lookKind(l.kind).one.toLowerCase()})
                      </option>
                    ))}
                  </select>
                </label>
              )}
              {r.type === "deck" && (
                <label>
                  Deck
                  <select
                    value={r.deckId}
                    disabled={disabled}
                    onChange={(e) => {
                      const d = decks?.find((x) => x.id === e.target.value);
                      if (d) edit(i, giveDeck(d));
                    }}
                  >
                    {!decks?.some((d) => d.id === r.deckId) && <option value={r.deckId}>{decks ? "A missing deck" : r.name || "A deck"}</option>}
                    {decks?.map((d) => (
                      <option key={d.id} value={d.id}>
                        {d.name}
                      </option>
                    ))}
                  </select>
                </label>
              )}
              {r.type === "unlockPack" && (
                <>
                  <NumberInput label="Packs" value={r.count} min={1} max={100} disabled={disabled} onChange={(v) => edit(i, { ...r, count: whole(v, 100) })} />
                  <label>
                    Unlock Pack
                    <select value={r.packId} disabled={disabled} onChange={(e) => edit(i, { ...r, packId: e.target.value })}>
                      {!unlocks.some((p) => p.id === r.packId) && <option value={r.packId}>A missing Unlock Pack</option>}
                      {unlocks.map((p) => (
                        <option key={p.id} value={p.id}>
                          {p.name}
                        </option>
                      ))}
                    </select>
                  </label>
                </>
              )}
              {extra?.(i, r)}
              <button type="button" className="danger small" disabled={disabled} aria-label={`Remove reward ${i + 1}`} onClick={() => onChange(list.filter((_, j) => j !== i))}>
                Remove
              </button>
            </div>
            {problem && <p className="small danger-text">{problem}</p>}
            {r.type === "deck" && <p className="small muted">Players have this deck only once they get it.</p>}
          </div>
        );
      })}
      {!single && <label>
        {addLabel}
        <select
          value=""
          disabled={disabled || list.length >= max}
          onChange={(e) => {
            const f = make[e.target.value as Reward["type"]];
            if (f) onChange([...list, f()]);
          }}
        >
          <option value="">Choose what to give…</option>
          {kinds.map((t) => (
            <option key={t} value={t} disabled={!make[t]}>
              {LABELS[t]}
              {make[t] ? "" : " (none in this game yet)"}
            </option>
          ))}
        </select>
      </label>}
    </div>
  );
}
