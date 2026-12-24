// Editors for the login calendar and the reward tracks.
import { useState } from "react";
import type { Card, GameRules, SetupSnapshot } from "../api/types";
import { RewardsEditor } from "../progression/RewardsEditor";
import { rewardText } from "../progression/goals";
import type { Reward } from "../progression/goalTypes";
import { Check, NumberInput } from "../setup/controls";
import { DatesField, whenText } from "../shop/dates";
import { MAX_LOGIN_DAYS, MAX_STEPS, MAX_TRACKS, newTrack, nextStep, removeTrack, sampleDays } from "./model";
import type { LoginRules, Track, TrackStep } from "./types";

interface Props {
  snap: SetupSnapshot;
  cards: Card[];
  disabled?: boolean;
}
const whole = (v: number | null, min: number, max: number) => Math.max(min, Math.min(max, Math.round(v ?? min)));
const inWords = (rules: GameRules, rewards: Reward[] | undefined, cards: Card[]) => (rewards?.length ? rewards.map((r) => rewardText(rules, r, (id) => cards.find((c) => c.id === id)?.name)).join(", ") : "nothing");

/** One gift or prize: what it gives in words, and the editor behind it. */
function Prizes({ what, rewards, open, onOpen, snap, cards, disabled, onChange }: Props & { what: string; rewards: Reward[] | undefined; open: boolean; onOpen: () => void; onChange: (r: Reward[]) => void }) {
  return (
    <>
      <button type="button" className="link" aria-expanded={open} aria-label={`Change ${what}`} onClick={onOpen}>
        {inWords(snap.rules, rewards, cards)}
      </button>
      {open && <RewardsEditor value={rewards} snap={snap} cards={cards} disabled={disabled} onChange={onChange} />}
    </>
  );
}

export function LoginEditor({ value, snap, cards, disabled, onChange }: Props & { value: LoginRules | undefined; onChange: (l: LoginRules) => void }) {
  const [open, setOpen] = useState<number | null>(null);
  const l = value ?? { enabled: false };
  const days = l.days ?? [];
  const set = (patch: Partial<LoginRules>) => onChange({ ...l, ...patch });
  return (
    <div className="stack">
      <Check label="Players get a gift each day they open the game" checked={l.enabled} disabled={disabled} onChange={(enabled) => set({ enabled, days: enabled && !days.length ? sampleDays(snap.rules, 7, cards) : days })} />
      <div className="row wrap">
        <label>
          Heading
          <input value={l.name ?? ""} maxLength={60} placeholder="Daily gifts" disabled={disabled} onChange={(e) => set({ name: e.target.value || undefined })} />
        </label>
        <Check label="Start over after the last gift" checked={!!l.again} disabled={disabled} onChange={(again) => set({ again })} />
        <Check label="Missing a day goes back to the first gift" checked={!!l.inARow} disabled={disabled} onChange={(inARow) => set({ inARow })} />
      </div>
      <ol className="plain-list gift-edit" aria-label="Gifts">
        {days.map((d, i) => (
          <li key={i} className="stack tight">
            <div className="row wrap">
              <strong>Day {i + 1}</strong>
              <Prizes what={`day ${i + 1}`} rewards={d.rewards} open={open === i} onOpen={() => setOpen(open === i ? null : i)} snap={snap} cards={cards} disabled={disabled} onChange={(rewards) => set({ days: days.map((x, k) => (k === i ? { rewards } : x)) })} />
              <span className="spacer" />
              <button type="button" className="icon danger" disabled={disabled} aria-label={`Remove day ${i + 1}`} onClick={() => set({ days: days.filter((_, k) => k !== i) })}>
                ×
              </button>
            </div>
          </li>
        ))}
      </ol>
      <div className="row wrap">
        <button type="button" disabled={disabled || days.length >= MAX_LOGIN_DAYS} onClick={() => set({ days: [...days, { rewards: days.length ? structuredClone(days[days.length - 1].rewards) : [] }] })}>
          Add a day
        </button>
        {[7, 28].map((n) => (
          <button key={n} type="button" disabled={disabled || days.length + n > MAX_LOGIN_DAYS} onClick={() => set({ days: [...days, ...sampleDays(snap.rules, n, cards)] })}>
            Add {n} ready-made days
          </button>
        ))}
      </div>
    </div>
  );
}

export function TrackList({ snap, cards, disabled, onRules }: Props & { onRules: (r: GameRules) => void }) {
  const rules = snap.rules;
  const tracks = rules.live?.tracks ?? [];
  const [at, setAt] = useState<string | null>(null);
  const track = tracks.find((t) => t.id === at) ?? tracks[0];
  const put = (list: Track[]) => onRules({ ...rules, live: { ...rules.live, tracks: list } });
  const add = () => {
    const t = { ...newTrack(tracks.length), steps: [{ ...nextStep([]) }] };
    put([...tracks, t]);
    setAt(t.id);
  };
  return (
    <div className="live-studio">
      <div className="stack tight">
        {tracks.map((t) => (
          <button key={t.id} type="button" className="live-pick" aria-pressed={t.id === track?.id} onClick={() => setAt(t.id)}>
            {t.name || "No name"}
            <small>
              {t.steps?.length ?? 0} prizes{t.dates ? ` · ${whenText(t.dates)}` : ""}
            </small>
          </button>
        ))}
        <button type="button" disabled={disabled || tracks.length >= MAX_TRACKS} onClick={add}>
          Add a reward track
        </button>
      </div>
      {track ? (
        <TrackEditor key={track.id} track={track} snap={snap} cards={cards} disabled={disabled} onChange={(t) => put(tracks.map((x) => (x.id === t.id ? t : x)))} onDelete={() => onRules(removeTrack(rules, track.id))} />
      ) : (
        <p className="muted">A reward track is a path of prizes. Players earn points by playing, and every prize they reach is theirs at once.</p>
      )}
    </div>
  );
}

function TrackEditor({ track: t, snap, cards, disabled, onChange, onDelete }: Props & { track: Track; onChange: (t: Track) => void; onDelete: () => void }) {
  const [open, setOpen] = useState<string | null>(null);
  const [every, setEvery] = useState(20);
  const steps = t.steps ?? [];
  const set = (patch: Partial<Track>) => onChange({ ...t, ...patch });
  const setStep = (s: TrackStep) => set({ steps: steps.map((x) => (x.id === s.id ? s : x)) });
  const num = (key: "perWin" | "perLoss" | "perMatch" | "perQuest" | "minTurns", label: string, max = 1000000) => <NumberInput label={label} value={t[key]} min={0} max={max} disabled={disabled} onChange={(v) => set({ [key]: whole(v, 0, max) })} />;
  const none = !t.perWin && !t.perLoss && !t.perMatch && !t.perQuest;
  const wins = t.perWin + t.perMatch;
  const last = Math.max(0, ...steps.map((s) => s.points));
  return (
    <div className="stack" role="group" aria-label={`Reward track ${t.name}`}>
      <div className="row wrap">
        <label>
          Name
          <input value={t.name} maxLength={60} disabled={disabled} onChange={(e) => set({ name: e.target.value })} />
        </label>
        <label className="grow">
          Description
          <input value={t.description ?? ""} maxLength={600} disabled={disabled} onChange={(e) => set({ description: e.target.value || undefined })} />
        </label>
        <button type="button" className="danger" disabled={disabled} onClick={onDelete}>
          Delete the track
        </button>
      </div>
      <DatesField label="Only for a season" of={t.name || "the track"} member={["tracks", t.id]} value={t.dates} canRepeat disabled={disabled} onChange={(dates) => set({ dates })} />
      <fieldset className="stack tight">
        <legend>Points</legend>
        <div className="row wrap">
          {num("perWin", "Per win")}
          {num("perLoss", "Per loss")}
          {num("perMatch", "Per finished match")}
          {num("perQuest", "Per quest done")}
          {num("minTurns", "Earned from turn", 1000)}
        </div>
        {none ? <p className="small danger-text">Nothing gives points, so nobody can move along it.</p> : last > 0 && wins > 0 && <p className="small muted">The last prize takes about {Math.ceil(last / wins)} wins.</p>}
      </fieldset>
      <h3>Prizes</h3>
      <ol className="plain-list gift-edit step-edit" aria-label="Prizes">
        {steps.map((s, i) => (
          <li key={s.id} className="stack tight">
            <div className="row wrap">
              <NumberInput label={`Points for prize ${i + 1}`} value={s.points} min={1} max={1000000} disabled={disabled} onChange={(v) => setStep({ ...s, points: whole(v, 1, 1000000) })} />
              <Prizes what={`prize ${i + 1}`} rewards={s.rewards} open={open === s.id} onOpen={() => setOpen(open === s.id ? null : s.id)} snap={snap} cards={cards} disabled={disabled} onChange={(rewards) => setStep({ ...s, rewards })} />
              <span className="spacer" />
              <button type="button" className="icon danger" disabled={disabled} aria-label={`Remove prize ${i + 1}`} onClick={() => set({ steps: steps.filter((x) => x.id !== s.id) })}>
                ×
              </button>
            </div>
          </li>
        ))}
      </ol>
      <div className="row wrap">
        <button
          type="button"
          disabled={disabled || steps.length >= MAX_STEPS}
          onClick={() => {
            const s = nextStep(steps);
            set({ steps: [...steps, s] });
            setOpen(s.id);
          }}
        >
          Add a prize
        </button>
        <NumberInput label="Points between prizes" value={every} min={1} max={10000} disabled={disabled} onChange={(v) => setEvery(whole(v, 1, 10000))} />
        <button type="button" disabled={disabled || !steps.length} onClick={() => set({ steps: steps.map((s, i) => ({ ...s, points: (i + 1) * every })) })}>
          Space them evenly
        </button>
      </div>
    </div>
  );
}
