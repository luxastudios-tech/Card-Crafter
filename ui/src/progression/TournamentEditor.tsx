// The studio's list of tournaments and the editor for one.
import { BackgroundPicker } from "../table/BackgroundPicker";
import { useState } from "react";
import type { Asset, Card, Deck, SetupSnapshot } from "../api/types";
import { ImageSelect } from "../components/ImageSelect";
import { Check, MoveButtons, NumberInput, moveItem } from "../setup/controls";
import { RewardsEditor } from "./RewardsEditor";
import { currencies, newId } from "./goals";
import { DECKS, FORMATS, MIN_PLAYERS, maxPlayers, newTournament, ordinal, tournamentProblem, tournamentText } from "./tournaments";
import type { Prize, TournamentDecks, TournamentFormat, TournamentRules } from "./tournamentTypes";

interface Props {
  snap: SetupSnapshot;
  cards: Card[];
  images: Asset[];
  disabled?: boolean;
}

const clamp = (v: number | null, min: number, max: number) => Math.max(min, Math.min(max, Math.round(v ?? min)));

function OneTournament({ t, snap, cards, images, disabled, onChange }: Props & { t: TournamentRules; onChange: (t: TournamentRules) => void }) {
  const set = (patch: Partial<TournamentRules>) => onChange({ ...t, ...patch });
  const money = currencies(snap.rules);
  const prizes = t.prizes ?? [];
  const setPrize = (i: number, p: Partial<Prize>) => set({ prizes: prizes.map((x, j) => (j === i ? { ...x, ...p } : x)) });
  const nextPlace = Array.from({ length: t.players }, (_, i) => i + 1).find((n) => !prizes.some((p) => p.place === n));
  return (
    <div className="stack goal-editor" role="group" aria-label={`Editing ${t.name || "a tournament"}`}>
      <div className="row wrap">
        <label>
          Name
          <input value={t.name} maxLength={60} disabled={disabled} onChange={(e) => set({ name: e.target.value })} />
        </label>
        <label>
          Format
          <select value={t.format} disabled={disabled} onChange={(e) => set({ format: e.target.value as TournamentFormat })}>
            {FORMATS.map((f) => (
              <option key={f.format} value={f.format}>
                {f.label}
              </option>
            ))}
          </select>
        </label>
        <label>
          Decks
          <select
            value={t.decks}
            disabled={disabled}
            onChange={(e) => {
              const decks = e.target.value as TournamentDecks;
              set({ decks, players: Math.min(t.players, maxPlayers(decks)) });
            }}
          >
            {DECKS.map((d) => (
              <option key={d.decks} value={d.decks}>
                {d.label}
              </option>
            ))}
          </select>
        </label>
        <NumberInput label="Players" value={t.players} min={MIN_PLAYERS} max={maxPlayers(t.decks)} disabled={disabled} onChange={(v) => set({ players: clamp(v, MIN_PLAYERS, maxPlayers(t.decks)) })} />
        <label>
          A match is
          <select value={t.bestOf} disabled={disabled} onChange={(e) => set({ bestOf: Number(e.target.value) })}>
            <option value={1}>One game</option>
            <option value={3}>Best of 3</option>
            <option value={5}>Best of 5</option>
          </select>
        </label>
      </div>
      <p className="small muted">
        {FORMATS.find((f) => f.format === t.format)!.about} {DECKS.find((d) => d.decks === t.decks)!.about}
        {t.format === "roundRobin" && ` The player plays ${t.players - 1} matches.`}
      </p>
      <h4>Rivals</h4>
      {snap.aiOpponents.length > 0 && (
        <div className="row wrap" role="group" aria-label="Computer opponents that take part">
          {snap.aiOpponents.map((o) => (
            <Check
              key={o.id}
              label={o.name}
              checked={!!t.opponents?.includes(o.id)}
              disabled={disabled}
              onChange={(on) => set({ opponents: on ? [...(t.opponents ?? []), o.id] : t.opponents?.filter((x) => x !== o.id) })}
            />
          ))}
        </div>
      )}
      <div className="row wrap">
        <label>
          {snap.aiOpponents.length > 0 ? "Everyone else plays" : "Rivals play"}
          <select value={t.easy ? "easy" : "normal"} disabled={disabled} onChange={(e) => set({ easy: e.target.value === "easy" || undefined })}>
            <option value="easy">Easy</option>
            <option value="normal">Normal</option>
          </select>
        </label>
        <span className="small muted">
          {snap.aiOpponents.length > 0 ? `${t.players - 1} rivals take part: first the opponents ticked above, then unnamed ones.` : `${t.players - 1} rivals take part. Opponents you make under Opponents can be chosen here.`}
        </span>
      </div>
      <h4>Entry fee</h4>
      <div className="row wrap">
        <Check label="Entering costs something" checked={!!t.entry} disabled={disabled || (!t.entry && money.length === 0)} onChange={(on) => set({ entry: on ? { ...(money[0]?.id ? { currency: money[0].id } : {}), amount: 10 } : undefined })} />
        {money.length === 0 && !t.entry && <span className="small muted">The game has no currency yet.</span>}
        {t.entry && (
          <>
            <NumberInput label="Fee" value={t.entry.amount} min={1} max={1000000} disabled={disabled} onChange={(v) => set({ entry: { ...t.entry, amount: clamp(v, 1, 1000000) } })} />
            <label>
              Paid in
              <select value={t.entry.currency ?? ""} disabled={disabled} onChange={(e) => set({ entry: { amount: t.entry!.amount, ...(e.target.value ? { currency: e.target.value } : {}) } })}>
                {!money.some((m) => m.id === (t.entry!.currency ?? "")) && <option value={t.entry.currency ?? ""}>A currency that is off</option>}
                {money.map((m) => (
                  <option key={m.id} value={m.id}>
                    {m.name}
                  </option>
                ))}
              </select>
            </label>
          </>
        )}
      </div>
      <h4>Prizes</h4>
      <p className="small muted">A player gets the best prize their place reaches. A prize for 4th place or better also goes to 3rd when 3rd has none of its own.{t.format === "bracket" ? " Both who lose in the semifinals share 3rd place." : ""}</p>
      {prizes.map((p, i) => (
        <fieldset key={i} className="stack tight" aria-label={`Prize ${i + 1}`}>
          <div className="row wrap">
            <NumberInput label="This place or better" value={p.place} min={1} max={t.players} disabled={disabled} onChange={(v) => setPrize(i, { place: clamp(v, 1, t.players) })} />
            <strong>{p.place === 1 ? "The winner" : `Up to ${ordinal(p.place)} place`}</strong>
            <button type="button" className="danger small" disabled={disabled} aria-label={`Remove prize ${i + 1}`} onClick={() => set({ prizes: prizes.filter((_, j) => j !== i) })}>
              Remove
            </button>
          </div>
          <RewardsEditor value={p.rewards} snap={snap} cards={cards} disabled={disabled} onChange={(rewards) => setPrize(i, { rewards })} />
        </fieldset>
      ))}
      <div>
        <button type="button" disabled={disabled || nextPlace === undefined} onClick={() => set({ prizes: [...prizes, { place: nextPlace!, rewards: [] }] })}>
          Add a prize
        </button>
      </div>
      <div className="row wrap">
        <label>
          Picture
          <ImageSelect label="Picture" kind="artwork" value={t.imageAssetId ?? null} images={images} disabled={disabled} onChange={(id) => set({ imageAssetId: id ?? undefined })} />
        </label>
        <label className="grow">
          Description
          <input value={t.description ?? ""} maxLength={300} disabled={disabled} onChange={(e) => set({ description: e.target.value })} />
        </label>
      </div>
      <BackgroundPicker value={t.tableBackground} images={images} usual="The game's table" disabled={disabled} onChange={(tableBackground) => set({ tableBackground })} />
    </div>
  );
}

export function TournamentList({ list, decks, onChange, ...rest }: Props & { list: TournamentRules[]; decks: Deck[]; onChange: (l: TournamentRules[]) => void }) {
  const [open, setOpen] = useState<string | null>(null);
  const { disabled } = rest;
  const premade = decks.filter((d) => d.kind !== "secondary").length;
  const add = (t: TournamentRules) => {
    onChange([...list, t]);
    setOpen(t.id);
  };
  return (
    <div className="stack" role="group" aria-label="Tournaments">
      <ul className="plain-list goal-edit-list">
        {list.map((t, i) => {
          const problem = tournamentProblem(rest.snap.rules, t, premade);
          return (
            <li key={t.id} className="stack">
              <div className="row wrap">
                <button type="button" className="link goal-open" aria-expanded={open === t.id} onClick={() => setOpen(open === t.id ? null : t.id)}>
                  <strong>{t.name || "No name"}</strong>
                </button>
                <span className="small muted grow">{tournamentText(t)}</span>
                <MoveButtons index={i} length={list.length} label={t.name} disabled={disabled} onMove={(from, to) => onChange(moveItem(list, from, to))} />
                <button type="button" className="small" disabled={disabled || list.length >= 50} aria-label={`Duplicate ${t.name}`} onClick={() => add({ ...structuredClone(t), id: newId(), name: `${t.name} (copy)`.slice(0, 60) })}>
                  Duplicate
                </button>
                <button type="button" className="small danger" disabled={disabled} aria-label={`Delete ${t.name}`} onClick={() => onChange(list.filter((x) => x.id !== t.id))}>
                  Delete
                </button>
              </div>
              {problem && <p className="small danger-text">{problem}</p>}
              {open === t.id && <OneTournament t={t} {...rest} onChange={(x) => onChange(list.map((y) => (y.id === t.id ? x : y)))} />}
            </li>
          );
        })}
      </ul>
      <div>
        <button type="button" disabled={disabled || list.length >= 50} onClick={() => add(newTournament(list.length + 1))}>
          Add a tournament
        </button>
      </div>
    </div>
  );
}
