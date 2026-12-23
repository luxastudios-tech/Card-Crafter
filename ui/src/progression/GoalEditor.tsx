// The studio's list of achievements or quests, and the editor for one.
import { useState } from "react";
import type { Asset, Card, SetupSnapshot } from "../api/types";
import { ImageSelect } from "../components/ImageSelect";
import { Check, MoveButtons, NumberInput, moveItem } from "../setup/controls";
import { termFor } from "../table/terms";
import { GOAL_KINDS, fromMatches, goalText, newGoal, newId } from "./goals";
import type { CardPick, Goal, GoalKind } from "./goalTypes";
import { CardSelect, RewardsEditor } from "./RewardsEditor";

/** Which cards count: any mix of rarities, elements, types, sets, or cards by name. */
function PickEditor({ title, value, snap, cards, onChange, disabled, byName }: { title: string; value: CardPick | undefined; snap: SetupSnapshot; cards: Card[]; onChange: (p: CardPick) => void; disabled?: boolean; byName?: boolean }) {
  const p = value ?? {};
  const group = (key: "rarityIds" | "elementIds" | "cardTypeIds" | "setIds", label: string, items: { id: string; name: string }[]) =>
    items.length > 0 && (
      <div className="row wrap" role="group" aria-label={`${title}: ${label}`}>
        <span className="small muted pick-label">{label}</span>
        {items.map((x) => (
          <Check key={x.id} label={x.name} checked={!!p[key]?.includes(x.id)} disabled={disabled} onChange={(on) => onChange({ ...p, [key]: on ? [...(p[key] ?? []), x.id] : p[key]?.filter((i) => i !== x.id) })} />
        ))}
      </div>
    );
  return (
    <fieldset className="stack tight">
      <legend>{title}</legend>
      {group("rarityIds", "Rarity", snap.rarities)}
      {group("elementIds", "Element", snap.elements)}
      {group("cardTypeIds", "Type", snap.cardTypes)}
      {group("setIds", termFor(snap.rules.terms, "cardSet"), snap.cardSets ?? [])}
      {byName && (
        <div className="row wrap">
          {(p.cardIds ?? []).map((id) => (
            <span key={id} className="badge">
              {cards.find((c) => c.id === id)?.name ?? "A missing card"}{" "}
              <button type="button" className="link" disabled={disabled} aria-label={`Remove ${cards.find((c) => c.id === id)?.name ?? "missing card"}`} onClick={() => onChange({ ...p, cardIds: p.cardIds!.filter((x) => x !== id) })}>
                ×
              </button>
            </span>
          ))}
          <CardSelect label="Only these cards" value="" cards={cards.filter((c) => !p.cardIds?.includes(c.id))} disabled={disabled} onChange={(id) => id && onChange({ ...p, cardIds: [...(p.cardIds ?? []), id] })} />
        </div>
      )}
      <p className="small muted">Leave everything off to count any card.</p>
    </fieldset>
  );
}

function OneGoal({ goal: g, snap, cards, images, onChange, disabled, canBeSecret }: { goal: Goal; snap: SetupSnapshot; cards: Card[]; images: Asset[]; onChange: (g: Goal) => void; disabled?: boolean; canBeSecret: boolean }) {
  const set = (patch: Partial<Goal>) => onChange({ ...g, ...patch });
  const kind = GOAL_KINDS.find((k) => k.kind === g.kind)!;
  const matches = fromMatches(g.kind);
  const perMatch = g.kind === "playCards" || g.kind === "damage";
  const needsPacks = (g.kind === "openPacks" || g.kind === "collect") && !snap.rules.packs?.enabled;
  const needsCraft = g.kind === "craft" && !(snap.rules.packs?.enabled && snap.rules.packs.crafting?.enabled);
  return (
    <div className="stack goal-editor" role="group" aria-label={`Editing ${g.name || "a goal"}`}>
      <div className="row wrap">
        <label>
          Name
          <input value={g.name} maxLength={60} disabled={disabled} onChange={(e) => set({ name: e.target.value })} />
        </label>
        <label>
          What to do
          <select value={g.kind} disabled={disabled} onChange={(e) => set({ kind: e.target.value as GoalKind, count: g.count || 1 })}>
            {GOAL_KINDS.map((k) => (
              <option key={k.kind} value={k.kind}>
                {k.label}
              </option>
            ))}
          </select>
        </label>
        {!(g.kind === "collect" && g.count === 0) && <NumberInput label={kind.count} value={g.count} min={1} max={1000000} disabled={disabled} onChange={(v) => set({ count: Math.max(1, Math.min(1000000, Math.round(v ?? 1))) })} />}
        {g.kind === "collect" && <Check label="Every card that fits" checked={g.count === 0} disabled={disabled} onChange={(on) => set({ count: on ? 0 : 10 })} />}
      </div>
      <p aria-label="In words">
        <strong>{goalText(g, snap, (id) => cards.find((c) => c.id === id)?.name)}</strong>
      </p>
      {needsPacks && <p className="small danger-text">Card packs are off, so players cannot reach this.</p>}
      {needsCraft && <p className="small danger-text">Crafting is off, so players cannot reach this.</p>}
      {(g.kind === "playCards" || g.kind === "collect") && <PickEditor title="Cards that count" value={g.cards} snap={snap} cards={cards} byName disabled={disabled} onChange={(p) => set({ cards: p })} />}
      {matches && (
        <details open={!!(g.deck || g.opponentId || g.computerOnly || g.maxTurns || g.oneMatch) || undefined}>
          <summary>Only some matches</summary>
          <div className="stack tight">
            <div className="row wrap">
              <label>
                Against
                <select
                  value={g.opponentId ?? (g.computerOnly ? "computer" : "")}
                  disabled={disabled}
                  onChange={(e) => {
                    const v = e.target.value;
                    set({ computerOnly: v === "computer" || undefined, opponentId: v && v !== "computer" ? v : undefined });
                  }}
                >
                  <option value="">Anyone</option>
                  <option value="computer">The computer</option>
                  {snap.aiOpponents.map((o) => (
                    <option key={o.id} value={o.id}>
                      {o.name}
                    </option>
                  ))}
                </select>
              </label>
              <NumberInput label="Over by turn" value={g.maxTurns ?? null} allowEmpty min={1} max={1000} disabled={disabled} onChange={(v) => set({ maxTurns: v ? Math.min(1000, Math.round(v)) : undefined })} />
              {perMatch && <Check label="All in one match" checked={!!g.oneMatch} disabled={disabled} onChange={(on) => set({ oneMatch: on || undefined })} />}
            </div>
            <PickEditor title="Only with these cards in the deck" value={g.deck} snap={snap} cards={cards} disabled={disabled} onChange={(p) => set({ deck: p })} />
          </div>
        </details>
      )}
      <h4>Reward</h4>
      <RewardsEditor value={g.rewards} snap={snap} cards={cards} disabled={disabled} onChange={(rewards) => set({ rewards })} />
      <div className="row wrap">
        <label>
          Picture
          <ImageSelect label="Picture" kind="icons" value={g.iconAssetId ?? null} images={images} disabled={disabled} onChange={(id) => set({ iconAssetId: id ?? undefined })} />
        </label>
        <label className="grow">
          Description (instead of the sentence above)
          <input value={g.description ?? ""} maxLength={300} disabled={disabled} onChange={(e) => set({ description: e.target.value })} />
        </label>
        {canBeSecret && <Check label="Secret until reached" checked={!!g.secret} disabled={disabled} onChange={(on) => set({ secret: on || undefined })} />}
      </div>
    </div>
  );
}

export function GoalList({ title, word, goals, snap, cards, images, onChange, disabled, canBeSecret = false }: { title: string; /** "achievement" or "quest". */ word: string; goals: Goal[]; snap: SetupSnapshot; cards: Card[]; images: Asset[]; onChange: (g: Goal[]) => void; disabled?: boolean; canBeSecret?: boolean }) {
  const [open, setOpen] = useState<string | null>(null);
  const add = (g: Goal) => {
    onChange([...goals, g]);
    setOpen(g.id);
  };
  return (
    <div className="stack" role="group" aria-label={title}>
      <ul className="plain-list goal-edit-list">
        {goals.map((g, i) => (
          <li key={g.id} className="stack">
            <div className="row wrap">
              <button type="button" className="link goal-open" aria-expanded={open === g.id} onClick={() => setOpen(open === g.id ? null : g.id)}>
                <strong>{g.name || "No name"}</strong>
              </button>
              <span className="small muted grow">{goalText(g, snap, (id) => cards.find((c) => c.id === id)?.name)}</span>
              <MoveButtons index={i} length={goals.length} label={g.name} disabled={disabled} onMove={(from, to) => onChange(moveItem(goals, from, to))} />
              <button type="button" className="small" disabled={disabled} aria-label={`Duplicate ${g.name}`} onClick={() => add({ ...structuredClone(g), id: newId(), name: `${g.name} (copy)`.slice(0, 60) })}>
                Duplicate
              </button>
              <button type="button" className="small danger" disabled={disabled} aria-label={`Delete ${g.name}`} onClick={() => onChange(goals.filter((x) => x.id !== g.id))}>
                Delete
              </button>
            </div>
            {!g.name.trim() && <p className="small danger-text">It needs a name.</p>}
            {open === g.id && <OneGoal goal={g} snap={snap} cards={cards} images={images} disabled={disabled} canBeSecret={canBeSecret} onChange={(x) => onChange(goals.map((y) => (y.id === g.id ? x : y)))} />}
          </li>
        ))}
      </ul>
      <div>
        <button type="button" disabled={disabled} onClick={() => add(newGoal(`${word[0].toUpperCase()}${word.slice(1)} ${goals.length + 1}`))}>
          Add {/^[aeiou]/.test(word) ? "an" : "a"} {word}
        </button>
      </div>
    </div>
  );
}
