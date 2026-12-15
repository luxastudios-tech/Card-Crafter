// Card editor: what a leader card sets for its player (games whose leader
// rule lets leaders set player stats). Every number is optional; blank uses
// the game's own rules.
import { useEffect, useState } from "react";
import { api } from "../api/client";
import type { Card, LeaderResourceStats, LeaderStats, SetupSnapshot } from "../api/types";
import { DeckRuleList } from "../setup/RulesEditor";
import { NumberInput } from "../setup/controls";

/** Drop blank settings so an untouched section saves nothing. */
export function tidyLeaderStats(s: LeaderStats): LeaderStats | undefined {
  const out: LeaderStats = {};
  const res: Record<string, LeaderResourceStats> = {};
  for (const [id, r] of Object.entries(s.resources ?? {})) {
    const x: LeaderResourceStats = {};
    if (r.starting !== undefined && r.starting !== null) x.starting = r.starting;
    if (r.perTurn !== undefined && r.perTurn !== null) x.perTurn = r.perTurn;
    if (r.max !== undefined && r.max !== null) x.max = r.max;
    if (Object.keys(x).length) res[id] = x;
  }
  if (Object.keys(res).length) out.resources = res;
  if (s.startingHand !== undefined && s.startingHand !== null) out.startingHand = s.startingHand;
  if (s.drawPerTurn !== undefined && s.drawPerTurn !== null) out.drawPerTurn = s.drawPerTurn;
  const cards = (s.startingCards ?? []).filter((c) => c.cardId && c.count > 0);
  if (cards.length) out.startingCards = cards;
  if (s.deckRules?.length) out.deckRules = s.deckRules;
  for (const k of ["deckMinSize", "deckMaxSize", "secondaryMinSize", "secondaryMaxSize"] as const) {
    const v = s[k];
    if (v !== undefined && v !== null) out[k] = v;
  }
  if (s.secondaryCardTypeIds?.length) out.secondaryCardTypeIds = s.secondaryCardTypeIds;
  if (s.secondaryDeckRules?.length) out.secondaryDeckRules = s.secondaryDeckRules;
  return Object.keys(out).length ? out : undefined;
}

const num = (v: number | null) => (v === null ? undefined : v);

export function LeaderStatsSection({
  snap,
  value,
  on,
  cardId,
  disabled,
  onToggle,
  onChange,
}: {
  snap: SetupSnapshot;
  value: LeaderStats | undefined;
  on: boolean;
  cardId?: string;
  disabled?: boolean;
  onToggle: (on: boolean) => void;
  onChange: (v: LeaderStats) => void;
}) {
  const label = snap.rules.deck.leader?.label.trim() || "Leader";
  const second = snap.rules.deck.secondary;
  const s = value ?? {};
  const [cards, setCards] = useState<Card[]>([]);
  useEffect(() => {
    if (!on) return;
    let cancelled = false;
    api
      .listCards({})
      .then((list) => !cancelled && setCards(list))
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [on]);
  const setRes = (id: string, patch: Partial<LeaderResourceStats>) => onChange({ ...s, resources: { ...(s.resources ?? {}), [id]: { ...(s.resources?.[id] ?? {}), ...patch } } });
  const starting = s.startingCards ?? [];
  const setStarting = (list: { cardId: string; count: number }[]) => onChange({ ...s, startingCards: list });
  const cardName = (id: string) => cards.find((c) => c.id === id)?.name;
  const rules = snap.rules;

  return (
    <fieldset className="stack leader-stats" data-testid="leader-stats">
      <legend>{label} stats</legend>
      <label className="check">
        <input type="checkbox" checked={on} disabled={disabled} onChange={(e) => onToggle(e.target.checked)} />
        This card has its own stats as a {label}
      </label>
      {!on && <p className="muted small">Off: when this card leads a deck, its player uses the game&apos;s normal numbers.</p>}
      {on && (
        <>
          <p className="muted small">
            When this card leads a deck, its player plays with these numbers instead of the game&apos;s. Leave a box blank to keep the game&apos;s number.
          </p>
          {snap.resources.length > 0 && (
            <table className="table compact" aria-label={`${label} resources`}>
              <thead>
                <tr>
                  <th>Resource</th>
                  <th>Starts with</th>
                  <th>Gain each turn</th>
                  <th>Maximum</th>
                </tr>
              </thead>
              <tbody>
                {snap.resources.map((r) => {
                  const o = s.resources?.[r.id] ?? {};
                  const d = r.data;
                  return (
                    <tr key={r.id}>
                      <td>{r.name}</td>
                      <td>
                        <input
                          type="number"
                          className="narrow"
                          aria-label={`${r.name} starts with`}
                          placeholder={String(d.startingValue)}
                          value={o.starting ?? ""}
                          disabled={disabled}
                          onChange={(e) => setRes(r.id, { starting: e.target.value === "" ? undefined : Number(e.target.value) })}
                        />
                      </td>
                      <td>
                        <input
                          type="number"
                          className="narrow"
                          aria-label={`${r.name} gain each turn`}
                          placeholder={String(d.generation.perTurn)}
                          value={o.perTurn ?? ""}
                          disabled={disabled}
                          onChange={(e) => setRes(r.id, { perTurn: e.target.value === "" ? undefined : Number(e.target.value) })}
                        />
                      </td>
                      <td>
                        <input
                          type="number"
                          className="narrow"
                          aria-label={`${r.name} maximum`}
                          placeholder={d.maxValue === null ? "none" : String(d.maxValue)}
                          value={o.max ?? ""}
                          disabled={disabled}
                          onChange={(e) => setRes(r.id, { max: e.target.value === "" ? undefined : Number(e.target.value) })}
                        />
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          )}
          <div className="row wrap">
            <NumberInput
              label={`Starting hand (game: ${rules.setup.startingHand})`}
              value={s.startingHand ?? null}
              allowEmpty
              min={0}
              max={100}
              disabled={disabled}
              onChange={(v) => onChange({ ...s, startingHand: num(v) })}
            />
            <NumberInput
              label={`Cards drawn each turn (game: ${rules.turn.drawPerTurn})`}
              value={s.drawPerTurn ?? null}
              allowEmpty
              min={0}
              max={100}
              disabled={disabled}
              onChange={(v) => onChange({ ...s, drawPerTurn: num(v) })}
            />
          </div>
          <p className="small">Starting cards: shuffled into the player&apos;s deck when the match begins (they are extra, not part of the saved deck)</p>
          {starting.map((c, i) => (
            <div className="row wrap" key={i} data-testid="leader-starting-card">
              <label>
                Card
                <select
                  value={c.cardId}
                  disabled={disabled}
                  onChange={(e) => setStarting(starting.map((x, j) => (j === i ? { ...x, cardId: e.target.value } : x)))}
                >
                  <option value="">Choose…</option>
                  {c.cardId && !cardName(c.cardId) && <option value={c.cardId}>(missing card)</option>}
                  {cards
                    .filter((x) => x.id !== cardId)
                    .map((x) => (
                      <option key={x.id} value={x.id}>
                        {x.name}
                      </option>
                    ))}
                </select>
              </label>
              <NumberInput
                label="Copies"
                value={c.count}
                min={1}
                max={40}
                disabled={disabled}
                onChange={(v) => setStarting(starting.map((x, j) => (j === i ? { ...x, count: v ?? 1 } : x)))}
              />
              <button type="button" className="link danger-text" disabled={disabled} onClick={() => setStarting(starting.filter((_, j) => j !== i))}>
                Remove
              </button>
            </div>
          ))}
          <div>
            <button type="button" disabled={disabled || starting.length >= 60} onClick={() => setStarting([...starting, { cardId: "", count: 1 }])}>
              Add starting card
            </button>
          </div>
          <p className="small">Proficiencies and deficiencies: deck limits only for decks this card leads</p>
          <p className="muted small">For example, at most 0 Water cards, or at least 10 Fire cards. They are checked with the game&apos;s own deck rules.</p>
          <DeckRuleList rules={s.deckRules ?? []} snap={snap} disabled={disabled} onChange={(deckRules) => onChange({ ...s, deckRules })} />
          <p className="small">Deck size for decks this card leads (blank: the game&apos;s)</p>
          <div className="row wrap">
            <NumberInput label="Fewest cards" value={s.deckMinSize ?? null} allowEmpty min={0} max={1000} disabled={disabled} onChange={(v) => onChange({ ...s, deckMinSize: num(v) })} />
            <NumberInput label="Most cards" value={s.deckMaxSize ?? null} allowEmpty min={0} max={1000} disabled={disabled} onChange={(v) => onChange({ ...s, deckMaxSize: num(v) })} />
          </div>
          {second && (
            <div className="stack" aria-label={`${second.label || "Secondary"} deck for this ${label}`}>
              <p className="small">
                {second.label || "Secondary"} deck rules for decks built for this {label} (blank: the game&apos;s)
              </p>
              <div className="row wrap">
                <NumberInput label={`Fewest ${second.label || "secondary"} cards`} value={s.secondaryMinSize ?? null} allowEmpty min={0} max={1000} disabled={disabled} onChange={(v) => onChange({ ...s, secondaryMinSize: num(v) })} />
                <NumberInput label={`Most ${second.label || "secondary"} cards`} value={s.secondaryMaxSize ?? null} allowEmpty min={0} max={1000} disabled={disabled} onChange={(v) => onChange({ ...s, secondaryMaxSize: num(v) })} />
              </div>
              {snap.cardTypes.length > 0 && (
                <>
                  <p className="small">Card types allowed in it (none ticked: as the game says)</p>
                  <div className="row wrap">
                    {snap.cardTypes.map((t) => {
                      const ids = s.secondaryCardTypeIds ?? [];
                      return (
                        <label key={t.id} className="check">
                          <input
                            type="checkbox"
                            checked={ids.includes(t.id)}
                            disabled={disabled}
                            onChange={(e) => onChange({ ...s, secondaryCardTypeIds: e.target.checked ? [...ids.filter((x) => x !== t.id), t.id] : ids.filter((x) => x !== t.id) })}
                          />
                          {t.name}
                        </label>
                      );
                    })}
                  </div>
                </>
              )}
              <DeckRuleList rules={s.secondaryDeckRules ?? []} snap={snap} disabled={disabled} onChange={(secondaryDeckRules) => onChange({ ...s, secondaryDeckRules })} />
            </div>
          )}
          <p className="muted small">To make cards cheaper or pricier under this {label}, give it an ongoing ability (such as Change a cost) that works in its starting zone.</p>
        </>
      )}
    </fieldset>
  );
}
