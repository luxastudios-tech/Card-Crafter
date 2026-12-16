// Game setup > Rules > Sound and music: a sound for each match and front end
// event, and the menu and battle music, each with its own volume.
import type { Asset, SoundCue, SoundEvent, SoundRules } from "../api/types";
import { SoundSelect, soundAssets } from "../components/SoundSelect";

export const SOUND_EVENTS: { id: SoundEvent; label: string; hint: string }[] = [
  { id: "matchStart", label: "Match starts", hint: "" },
  { id: "turnStart", label: "Turn starts", hint: "" },
  { id: "draw", label: "Cards drawn", hint: "once per draw, however many cards" },
  { id: "play", label: "Card played", hint: "" },
  { id: "ability", label: "Ability used", hint: "an ability is used or triggers" },
  { id: "attack", label: "Attack", hint: "" },
  { id: "block", label: "Block", hint: "" },
  { id: "damage", label: "Damage", hint: "a card or a player takes damage" },
  { id: "destroyed", label: "Card destroyed", hint: "a card leaves play" },
  { id: "discard", label: "Card discarded", hint: "" },
  { id: "shuffle", label: "Shuffle", hint: "" },
  { id: "token", label: "Token created", hint: "" },
  { id: "win", label: "Match won", hint: "" },
  { id: "lose", label: "Match lost", hint: "" },
  { id: "packOpen", label: "Pack opened", hint: "" },
  { id: "button", label: "Front end button", hint: "a button on the game's own screens" },
];

/** Drop empty parts so a game without sounds has no `sound` at all. */
export function cleanSound(s: SoundRules): SoundRules | undefined {
  const out: SoundRules = {};
  const events = Object.fromEntries(Object.entries(s.events ?? {}).filter(([, c]) => c?.assetId)) as SoundRules["events"];
  if (events && Object.keys(events).length) out.events = events;
  if (s.menuMusic?.assetId) out.menuMusic = s.menuMusic;
  if (s.battleMusic?.assetId) out.battleMusic = s.battleMusic;
  return Object.keys(out).length ? out : undefined;
}

function cue(id: string | null, old: SoundCue | undefined): SoundCue | undefined {
  if (!id) return undefined;
  const c: SoundCue = { assetId: id };
  if (old?.volume !== undefined && old.volume !== 100) c.volume = old.volume;
  return c;
}

function VolumeSlider({ label, value, disabled, onChange }: { label: string; value: number; disabled?: boolean; onChange: (v: number) => void }) {
  return (
    <label className="sound-volume" title="Volume">
      <input type="range" aria-label={label} min={0} max={100} step={5} value={value} disabled={disabled} onChange={(e) => onChange(Number(e.target.value))} />
      <span className="muted small">{value}%</span>
    </label>
  );
}

function CueRow({ label, hint, value, sounds, disabled, onChange }: { label: string; hint?: string; value: SoundCue | undefined; sounds: Asset[]; disabled?: boolean; onChange: (c: SoundCue | undefined) => void }) {
  const volume = value?.volume ?? 100;
  return (
    <div className="sound-row">
      <span className="sound-row-label">
        {label}
        {hint && <small className="muted"> ({hint})</small>}
      </span>
      <SoundSelect label={`${label} sound`} value={value?.assetId ?? null} sounds={sounds} volume={volume} disabled={disabled} onChange={(id) => onChange(cue(id, value))} />
      <VolumeSlider
        label={`${label} volume`}
        value={volume}
        disabled={disabled || !value}
        onChange={(v) => {
          if (!value) return;
          const next: SoundCue = { assetId: value.assetId };
          if (v !== 100) next.volume = v;
          onChange(next);
        }}
      />
    </div>
  );
}

export function SoundEditor({ value, assets, disabled, onChange }: { value: SoundRules | undefined; assets: Asset[]; disabled?: boolean; onChange: (s: SoundRules | undefined) => void }) {
  const s = value ?? {};
  const sounds = soundAssets(assets);
  const set = (patch: Partial<SoundRules>) => onChange(cleanSound({ ...s, ...patch }));
  const setEvent = (e: SoundEvent, c: SoundCue | undefined) => set({ events: { ...(s.events ?? {}), [e]: c } });
  return (
    <div className="stack">
      <p className="muted small">
        Sounds play on the test bench, in Game Studio and in CardForge Player. Pick a sound for any event you want to hear; events without one stay silent. Each sound's volume is a share of the player's own volume, which they set under Settings. Sound files (MP3, OGG, WAV or FLAC) are kept in the project's <code>assets/sounds</code> folder and travel with addons and published games.
      </p>
      <fieldset>
        <legend>Music</legend>
        <div className="sound-rows">
          <CueRow label="Menu music" hint="loops on the game's own screens in CardForge Player" value={s.menuMusic} sounds={sounds} disabled={disabled} onChange={(menuMusic) => set({ menuMusic })} />
          <CueRow label="Battle music" hint="loops during a match" value={s.battleMusic} sounds={sounds} disabled={disabled} onChange={(battleMusic) => set({ battleMusic })} />
        </div>
      </fieldset>
      <fieldset>
        <legend>Sound effects</legend>
        <div className="sound-rows">
          {SOUND_EVENTS.map((e) => (
            <CueRow key={e.id} label={e.label} hint={e.hint} value={s.events?.[e.id]} sounds={sounds} disabled={disabled} onChange={(c) => setEvent(e.id, c)} />
          ))}
        </div>
      </fieldset>
    </div>
  );
}

export function soundSummary(s: SoundRules | undefined): string {
  const n = Object.keys(s?.events ?? {}).length;
  const music = [s?.menuMusic ? "menu" : "", s?.battleMusic ? "battle" : ""].filter(Boolean);
  if (!n && !music.length) return "silent";
  return [n ? `${n} sound${n === 1 ? "" : "s"}` : "", music.length ? `${music.join(" and ")} music` : ""].filter(Boolean).join(" · ");
}
